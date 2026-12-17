//! Every function and import of a module, wherever it is nested, and when each import runs: Archify's `collectImports`
//! (`extract/py/collect.ts` @ 694919b8), over the statements and the few expressions that can hold an import call.

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Comprehension, ElifElseClause, ExceptHandler, Expr, ExprCall, MatchCase, Stmt, StmtFunctionDef, StmtTry, UnaryOp,
};
use ruff_text_size::{Ranged, TextSize};

use crate::adapters::python::intrinsics::{Home, guarded};
use crate::adapters::python::measure::{Lines, Measure};
use crate::bank::python as bank;
use crate::facts::{Facts, Flags, Function, Import, Kind};

/// The names a module binds to `typing.TYPE_CHECKING` and to `typing` itself, with the offset each is bound at: a
/// guard names them only after they exist.
#[derive(Default)]
struct Guard {
    checks: Vec<(String, TextSize)>,
    typings: Vec<(String, TextSize)>,
}

impl Guard {
    /// The bindings of the module's own statements: a name bound under a branch is not certain, so it is not read.
    fn of(body: &[Stmt]) -> Self {
        let mut guard = Self::default();
        for stmt in body {
            match stmt {
                Stmt::ImportFrom(found) if found.level == 0 && found.module.as_deref() == Some(bank::TYPING) => {
                    guard.checks.extend(
                        found
                            .names
                            .iter()
                            .filter(|alias| alias.name.as_str() == bank::TYPE_CHECKING)
                            .map(|alias| {
                                let local = alias.asname.as_ref().unwrap_or(&alias.name);
                                (local.as_str().to_owned(), found.start())
                            }),
                    );
                }
                Stmt::Import(found) => guard.typings.extend(
                    found
                        .names
                        .iter()
                        .filter(|alias| alias.name.as_str() == bank::TYPING)
                        .map(|alias| {
                            let local = alias.asname.as_ref().unwrap_or(&alias.name);
                            (local.as_str().to_owned(), found.start())
                        }),
                ),
                _ => {}
            }
        }
        guard
    }

    fn of_bound(names: &[(String, TextSize)], name: &str, before: TextSize) -> bool {
        names.iter().any(|(bound, at)| bound == name && *at < before)
    }

    /// Whether a test is `TYPE_CHECKING` or `typing.TYPE_CHECKING`, bound earlier.
    fn checks(&self, test: &Expr, before: TextSize) -> bool {
        match test {
            Expr::Name(name) => Self::of_bound(&self.checks, name.id.as_str(), before),
            Expr::Attribute(access) if access.attr.as_str() == bank::TYPE_CHECKING => {
                matches!(&*access.value, Expr::Name(base) if Self::of_bound(&self.typings, base.id.as_str(), before))
            }
            _ => false,
        }
    }
}

/// How a walk changes when its statements run.
type Shift = fn(Flags) -> Flags;

/// Every function and import of a module, wherever it is nested.
pub(crate) struct Collect<'s> {
    lines: &'s Lines,
    prefix: String,
    facts: Facts,
    /// When the statements being walked run.
    flags: Flags,
    guard: Guard,
    /// The body being walked: where a function defined now is.
    home: Home,
}

impl<'s> Collect<'s> {
    pub(crate) fn of(lines: &'s Lines, loc: u32, body: &[Stmt]) -> Self {
        Self {
            lines,
            prefix: String::new(),
            facts: Facts {
                loc,
                entry: guarded(body),
                ..Facts::default()
            },
            flags: Flags::default(),
            guard: Guard::of(body),
            home: Home::default(),
        }
    }

    pub(crate) fn into_facts(self) -> Facts {
        self.facts
    }

    /// Walk `walk` as `apply` says it runs: lazily, conditionally, or as a type-check.
    fn within(&mut self, apply: impl FnOnce(Flags) -> Flags, walk: impl FnOnce(&mut Self)) {
        let outer = self.flags;
        self.flags = apply(outer);
        walk(self);
        self.flags = outer;
    }

    /// The test, then each branch as it runs: a type-check guard loads nothing, and its `else` runs as written; any
    /// other test leaves every branch to chance.
    fn of_branches(&mut self, test: &Expr, body: &[Stmt], rest: &[ElifElseClause], at: TextSize) {
        self.visit_expr(test);
        let (negated, inner) = match test {
            Expr::UnaryOp(unary) if unary.op == UnaryOp::Not => (true, &*unary.operand),
            other => (false, other),
        };
        let (then, otherwise): (Shift, Shift) = match (self.guard.checks(inner, at), negated) {
            (true, false) => (Flags::typed, std::convert::identity),
            (true, true) => (std::convert::identity, Flags::typed),
            (false, _) => (Flags::conditionally, Flags::conditionally),
        };
        self.within(then, |this| this.visit_body(body));
        if let Some((clause, later)) = rest.split_first() {
            self.within(otherwise, |this| match &clause.test {
                Some(next) => this.of_branches(next, &clause.body, later, clause.start()),
                None => this.visit_body(&clause.body),
            });
        }
    }

    fn of_try(&mut self, found: &StmtTry) {
        self.within(Flags::conditionally, |this| {
            this.visit_body(&found.body);
            for handler in &found.handlers {
                let ExceptHandler::ExceptHandler(handler) = handler;
                this.visit_body(&handler.body);
            }
            this.visit_body(&found.orelse);
        });
        self.visit_body(&found.finalbody);
    }

    /// A call to the loader of modules, with a literal for its first argument, is an import of kind dynamic.
    fn of_call(&mut self, call: &ExprCall) {
        let loads = match &*call.func {
            Expr::Name(name) => bank::LOADERS.contains(&name.id.as_str()),
            Expr::Attribute(access) => {
                access.attr.as_str() == bank::IMPORT_MODULE
                    && matches!(&*access.value, Expr::Name(base) if base.id.as_str() == bank::IMPORTLIB)
            }
            _ => false,
        };
        let literal = call.arguments.args.first().and_then(|argument| match argument {
            Expr::StringLiteral(text) => Some(text.value.to_str().to_owned()),
            _ => None,
        });
        if let (true, Some(module)) = (loads, literal) {
            self.facts.imports.push(Import {
                level: 0,
                module,
                names: Vec::new(),
                flags: Flags {
                    kind: Kind::Dynamic,
                    ..self.flags
                },
            });
        }
    }

    fn of_comprehension<'a>(
        &mut self,
        generators: &'a [Comprehension],
        parts: impl IntoIterator<Item = &'a Expr>,
        apply: Shift,
    ) {
        let Some((first, rest)) = generators.split_first() else {
            return;
        };
        self.visit_expr(&first.iter);
        self.within(apply, |this| {
            this.visit_expr(&first.target);
            first.ifs.iter().for_each(|test| this.visit_expr(test));
            for generator in rest {
                this.visit_comprehension(generator);
            }
            parts.into_iter().for_each(|part| this.visit_expr(part));
        });
    }

    fn of_function(&mut self, def: &StmtFunctionDef) {
        let name = format!("{}{}", self.prefix, def.name.as_str());
        let measure = Measure::of(&def.body);
        self.facts.functions.push(Function {
            line: self.lines.line(def.name.start()),
            end: self.lines.line(def.end()),
            span: def.start().to_u32()..def.end().to_u32(),
            complexity: measure.complexity,
            nesting: measure.nesting,
            name: name.clone(),
            traits: self.home.traits(def),
        });
        let outer = std::mem::replace(&mut self.prefix, format!("{name}.{}.", bank::LOCALS));
        let home = std::mem::replace(&mut self.home, Home::Function);
        self.within(Flags::lazily, |this| this.visit_body(&def.body));
        self.home = home;
        self.prefix = outer;
    }
}

impl<'a> Visitor<'a> for Collect<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(def) => self.of_function(def),
            Stmt::ClassDef(class) => {
                let inner = format!("{}{}.", self.prefix, class.name.as_str());
                let outer = std::mem::replace(&mut self.prefix, inner);
                let home = std::mem::replace(&mut self.home, Home::Class(class.name.as_str().to_owned()));
                visitor::walk_stmt(self, stmt);
                self.home = home;
                self.prefix = outer;
            }
            Stmt::Import(found) => self.facts.imports.extend(found.names.iter().map(|alias| Import {
                level: 0,
                module: alias.name.as_str().to_owned(),
                names: vec!["*".to_owned()],
                flags: self.flags,
            })),
            Stmt::ImportFrom(found) => {
                let mut names = found
                    .names
                    .iter()
                    .map(|alias| alias.name.as_str().to_owned())
                    .collect::<Vec<_>>();
                names.sort();
                self.facts.imports.push(Import {
                    level: found.level,
                    module: found
                        .module
                        .as_ref()
                        .map_or_else(String::new, |m| m.as_str().to_owned()),
                    names,
                    flags: self.flags,
                });
            }
            Stmt::If(found) => self.of_branches(&found.test, &found.body, &found.elif_else_clauses, found.start()),
            Stmt::Try(found) => self.of_try(found),
            Stmt::For(found) => {
                self.visit_expr(&found.iter);
                self.within(Flags::conditionally, |this| {
                    this.visit_expr(&found.target);
                    this.visit_body(&found.body);
                    this.visit_body(&found.orelse);
                });
            }
            Stmt::While(found) => {
                self.visit_expr(&found.test);
                self.within(Flags::conditionally, |this| {
                    this.visit_body(&found.body);
                    this.visit_body(&found.orelse);
                });
            }
            Stmt::Match(found) => {
                self.visit_expr(&found.subject);
                self.within(Flags::conditionally, |this| {
                    found.cases.iter().for_each(|case| this.visit_match_case(case));
                });
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_match_case(&mut self, case: &'a MatchCase) {
        case.guard.iter().for_each(|guard| self.visit_expr(guard));
        self.visit_body(&case.body);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Call(call) => {
                self.of_call(call);
                visitor::walk_expr(self, expr);
            }
            Expr::Lambda(lambda) => self.within(Flags::lazily, |this| this.visit_expr(&lambda.body)),
            Expr::If(ternary) => {
                self.visit_expr(&ternary.test);
                self.within(Flags::conditionally, |this| {
                    this.visit_expr(&ternary.body);
                    this.visit_expr(&ternary.orelse);
                });
            }
            Expr::BoolOp(found) => {
                found.values.iter().enumerate().for_each(|(at, value)| match at {
                    0 => self.visit_expr(value),
                    _ => self.within(Flags::conditionally, |this| this.visit_expr(value)),
                });
            }
            Expr::ListComp(found) => self.of_comprehension(&found.generators, [&*found.elt], Flags::conditionally),
            Expr::SetComp(found) => self.of_comprehension(&found.generators, [&*found.elt], Flags::conditionally),
            Expr::DictComp(found) => self.of_comprehension(
                &found.generators,
                found.key.iter().map(|key| &**key).chain([&*found.value]),
                Flags::conditionally,
            ),
            Expr::Generator(found) => self.of_comprehension(&found.generators, [&*found.elt], Flags::deferred),
            _ => visitor::walk_expr(self, expr),
        }
    }
}
