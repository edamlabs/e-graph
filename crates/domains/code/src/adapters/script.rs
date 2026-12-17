//! JavaScript and TypeScript, parsed by `oxc_parser`. Functions, measures, imports and module resolution follow
//! Archify's TypeScript adapter (`extract/ts/{functions,index}.mjs`, `graphs/module.mjs` @ 694919b8) so the two
//! graphs compare. Resolution is TypeScript's `Bundler` mode run over the scan's tree, never the filesystem.

use egraph_engine::Source;
use foldhash::{HashMap, HashMapExt};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    AccessorProperty, Argument, ArrowFunctionExpression, AssignmentExpression, AssignmentTarget, BindingPattern,
    CallExpression, CatchClause, Class, ConditionalExpression, Declaration, DoWhileStatement, ExportAllDeclaration,
    ExportDeclaration, ExportDefaultDeclaration, ExportDefaultDeclarationKind, ExportFromDeclaration, Expression,
    ForInStatement, ForOfStatement, ForStatement, Function, FunctionType, IfStatement, ImportDeclaration,
    ImportExpression, LogicalExpression, MethodDefinition, MethodDefinitionKind, ObjectExpression, ObjectMethodKind,
    ObjectMethodProperty, ObjectProperty, PropertyDefinition, PropertyKey, Statement, SwitchCase, SwitchStatement,
    TSExportAssignment, TSImportEqualsDeclaration, TSModuleReference, TSType, TryStatement, VariableDeclarator,
    WhileStatement, WithStatement,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::{ParseOptions, Parser};
use oxc_span::{GetSpan, SourceType, Span};
use oxc_syntax::scope::ScopeFlags;
use serde_json::Value;

use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::script as bank;
use crate::facts::{Facts, Function as Fact, Import};

/// The JavaScript and TypeScript language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Script;

/// Line starts of a text, breaking on `\r\n`, `\r`, `\n` and the Unicode line and paragraph separators.
struct Lines(Vec<usize>);

impl Lines {
    fn of(text: &str) -> Self {
        let bytes = text.as_bytes();
        let starts = text.char_indices().filter_map(|(i, c)| match c {
            '\n' | '\u{2028}' | '\u{2029}' => Some(i + c.len_utf8()),
            '\r' if bytes.get(i + 1) != Some(&b'\n') => Some(i + 1),
            _ => None,
        });
        Self(std::iter::once(0).chain(starts).collect())
    }

    /// 1-based line holding a byte offset.
    fn line(&self, at: u32) -> u32 {
        u32::try_from(self.0.partition_point(|&start| start <= at as usize)).unwrap_or(u32::MAX)
    }
}

/// What binds a function to a name: the bare name, and the name as a qualified assignment spells it (`a.b = …`).
struct Binding {
    name: String,
    qual: String,
}

impl Binding {
    fn of(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            qual: name.to_owned(),
        }
    }
}

/// The measures of the function being walked; a class has one too, whose counts nobody reads.
struct Frame {
    complexity: u32,
    nesting: u32,
    depth: u32,
}

/// Every function and import of a file, with the measures of each function.
struct Collect<'s> {
    text: &'s str,
    lines: &'s Lines,
    facts: Facts,
    prefix: String,
    inside: bool,
    seen: HashMap<String, u32>,
    frames: Vec<Frame>,
    /// Name the parent gives the expression about to be visited; only the visit of that expression takes it.
    bound: Option<Binding>,
    /// Label of the call a callback is an argument of; only the visit of that callback takes it.
    call: Option<String>,
    /// Where the `export` of the declaration about to be visited starts.
    exported: Option<u32>,
    /// The `if` about to be visited is the `else` of another.
    chained: bool,
}

impl Collect<'_> {
    fn parse_text(&self, span: Span) -> &str {
        self.text
            .get(span.start as usize..span.end as usize)
            .unwrap_or_default()
    }

    fn parse_count(&mut self, paths: u32) {
        self.frames
            .last_mut()
            .iter_mut()
            .for_each(|frame| frame.complexity += paths);
    }

    fn parse_block(&mut self, deeper: bool, walk: impl FnOnce(&mut Self)) {
        let step = u32::from(deeper);
        self.frames.last_mut().iter_mut().for_each(|frame| {
            frame.depth += step;
            frame.nesting = frame.nesting.max(frame.depth);
        });
        walk(self);
        self.frames.last_mut().iter_mut().for_each(|frame| frame.depth -= step);
    }

    /// A class or a bound object: its name prefixes what it holds.
    fn parse_owner(&mut self, owner: Option<&str>, frame: bool, walk: impl FnOnce(&mut Self)) {
        let outer = self.prefix.clone();
        if let Some(name) = owner {
            self.prefix.push_str(name);
            self.prefix.push('.');
        }
        self.frames.extend(frame.then_some(Frame {
            complexity: 0,
            nesting: 0,
            depth: 0,
        }));
        walk(self);
        frame.then(|| self.frames.pop());
        self.prefix = outer;
    }

    /// `<anonymous>` or the callback's label, numbered when the same name was met before.
    fn parse_anonymous(&mut self, call: Option<String>) -> String {
        let name = format!("{}{}", self.prefix, call.unwrap_or_else(|| bank::ANONYMOUS.to_owned()));
        let count = self.seen.entry(name.clone()).or_insert(0);
        *count += 1;
        match *count {
            1 => name,
            n => format!("{name}#{n}"),
        }
    }

    /// A function with a body: recorded when it has a name or sits at module scope, folded into its container
    /// otherwise.
    fn parse_scope(&mut self, named: Option<Binding>, call: Option<String>, span: Span, walk: impl FnOnce(&mut Self)) {
        if named.is_none() && self.inside {
            return walk(self);
        }
        let name = match named {
            Some(binding) => format!("{}{}", self.prefix, binding.qual),
            None => self.parse_anonymous(call),
        };
        let at = self.facts.functions.len();
        self.facts.functions.push(Fact {
            name: name.clone(),
            line: self.lines.line(span.start),
            end: self.lines.line(span.end),
            complexity: 1,
            nesting: 0,
        });
        self.frames.push(Frame {
            complexity: 1,
            nesting: 0,
            depth: 0,
        });
        let outer = std::mem::replace(&mut self.prefix, format!("{name}{}", bank::LOCALS));
        let inside = std::mem::replace(&mut self.inside, true);
        walk(self);
        self.inside = inside;
        self.prefix = outer;
        self.frames.pop().into_iter().for_each(|frame| {
            self.facts.functions[at].complexity = frame.complexity;
            self.facts.functions[at].nesting = frame.nesting;
        });
    }

    /// The text of a property key as Archify names members: a computed key keeps its brackets.
    fn parse_key(&self, key: &PropertyKey<'_>) -> String {
        match key {
            PropertyKey::StaticIdentifier(found) => found.name.to_string(),
            PropertyKey::StaticStringLiteral(found) => found.value.display().to_string(),
            PropertyKey::StaticNumericLiteral(found) => Script::parse_number(found.value),
            PropertyKey::PrivateIdentifier(found) => format!("#{}", found.name),
            other => {
                let span = other.span();
                let open = self.text[..span.start as usize]
                    .rfind('[')
                    .unwrap_or(span.start as usize);
                let close = self.text[span.end as usize..]
                    .find(']')
                    .map_or(span.end as usize, |at| span.end as usize + at + 1);
                self.text[open..close].to_owned()
            }
        }
    }

    /// The name an assignment gives its right side: an identifier, or the member it sets.
    fn parse_target(&self, left: &AssignmentTarget<'_>) -> Option<Binding> {
        match left {
            AssignmentTarget::AssignmentTargetIdentifier(found) => Some(Binding::of(&found.name)),
            AssignmentTarget::StaticMemberExpression(found) => Some(Binding {
                name: found.property.name.to_string(),
                qual: format!("{}.{}", self.parse_text(found.object.span()), found.property.name),
            }),
            AssignmentTarget::PrivateFieldExpression(found) => Some(Binding {
                name: format!("#{}", found.field.name),
                qual: format!("{}.#{}", self.parse_text(found.object.span()), found.field.name),
            }),
            _ => None,
        }
    }

    /// The called name without its arguments: `server.on`, `run(…).then`.
    fn parse_callee(&self, callee: &Expression<'_>) -> String {
        match callee {
            Expression::Identifier(found) => found.name.to_string(),
            Expression::StaticMemberExpression(found) => {
                format!("{}.{}", self.parse_callee(&found.object), found.property.name)
            }
            Expression::PrivateFieldExpression(found) => {
                format!("{}.#{}", self.parse_callee(&found.object), found.field.name)
            }
            Expression::CallExpression(found) => format!("{}({})", self.parse_callee(&found.callee), bank::ELLIPSIS),
            Expression::ThisExpression(_) => "this".to_owned(),
            other => self
                .parse_text(other.span())
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(bank::CALLEE)
                .collect(),
        }
    }

    /// A literal that tells sibling callbacks apart: its text as JSON, cut when long.
    fn parse_literal(argument: &Argument<'_>) -> Option<String> {
        let text = match argument {
            Argument::StringLiteral(found) => Script::parse_json(&found.value.display().to_string()),
            Argument::NumericLiteral(found) => Script::parse_number(found.value),
            Argument::TemplateLiteral(found) if found.expressions.is_empty() => {
                Script::parse_json(&found.quasis.first().map_or_else(String::new, |quasi| {
                    quasi
                        .value
                        .cooked
                        .map_or_else(|| quasi.value.raw.to_string(), |c| c.display().to_string())
                }))
            }
            _ => return None,
        };
        Some(Script::parse_clip(&text, bank::LITERAL))
    }

    /// `<callback of CALLEE>` or `<callback of CALLEE(LITERAL)>`, when the argument is a function.
    fn parse_callback(&self, call: &CallExpression<'_>, argument: &Argument<'_>) -> Option<String> {
        let mut inner = argument.as_expression()?;
        while let Expression::ParenthesizedExpression(found) = inner {
            inner = &found.expression;
        }
        matches!(
            inner,
            Expression::FunctionExpression(_) | Expression::ArrowFunctionExpression(_)
        )
        .then(|| {
            let callee = self.parse_callee(&call.callee);
            let label = match call.arguments.iter().find_map(Self::parse_literal) {
                Some(key) => format!("{callee}({key})"),
                None => callee,
            };
            format!("<{} {}>", bank::CALLBACK, Script::parse_clip(&label, bank::LABEL))
        })
    }

    fn parse_import(&mut self, specifier: &str) {
        self.facts.imports.push(Import {
            level: 0,
            module: specifier.to_owned(),
            names: Vec::new(),
        });
    }

    /// A string, or a template without substitutions: the only specifiers that name a module.
    fn parse_specifier(&mut self, expression: &Expression<'_>) {
        let specifier = match expression {
            Expression::StringLiteral(found) => Some(found.value.display().to_string()),
            Expression::TemplateLiteral(found) if found.expressions.is_empty() => found
                .quasis
                .first()
                .and_then(|quasi| quasi.value.cooked)
                .map(|cooked| cooked.display().to_string()),
            _ => None,
        };
        if let Some(specifier) = specifier {
            self.parse_import(&specifier);
        }
    }

    fn parse_method(&mut self, kind: &str, key: &PropertyKey<'_>) -> Binding {
        Binding::of(&format!("{kind}{}", self.parse_key(key)))
    }
}

impl<'a> Visit<'a> for Collect<'_> {
    fn visit_ts_type(&mut self, _: &TSType<'a>) {}

    fn visit_expression(&mut self, it: &Expression<'a>) {
        let bound = self.bound.take();
        self.bound = match it {
            Expression::ParenthesizedExpression(_)
            | Expression::TSAsExpression(_)
            | Expression::TSSatisfiesExpression(_)
            | Expression::TSTypeAssertion(_)
            | Expression::FunctionExpression(_)
            | Expression::ArrowFunctionExpression(_)
            | Expression::ClassExpression(_)
            | Expression::ObjectExpression(_) => bound,
            _ => None,
        };
        walk::walk_expression(self, it);
        self.bound = None;
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        let (bound, call, exported) = (self.bound.take(), self.call.take(), self.exported.take());
        if it.body.is_none() {
            return;
        }
        let named = match (&it.id, it.r#type) {
            (Some(id), _) => Some(Binding::of(&id.name)),
            (None, FunctionType::FunctionDeclaration) => Some(Binding::of(bank::DEFAULT)),
            (None, _) => bound,
        };
        let span = Span::new(exported.unwrap_or(it.span.start), it.span.end);
        self.parse_scope(named, call, span, |this| walk::walk_function(this, it, flags));
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        let (bound, call) = (self.bound.take(), self.call.take());
        self.parse_scope(bound, call, it.span, |this| {
            walk::walk_arrow_function_expression(this, it);
        });
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        if it.value.body.is_none() {
            return;
        }
        let named = match it.kind {
            MethodDefinitionKind::Constructor => Binding::of(bank::CONSTRUCTOR),
            MethodDefinitionKind::Get => self.parse_method(bank::GET, &it.key),
            MethodDefinitionKind::Set => self.parse_method(bank::SET, &it.key),
            MethodDefinitionKind::Method => self.parse_method("", &it.key),
        };
        self.parse_scope(Some(named), None, it.span, |this| {
            this.visit_decorators(&it.decorators);
            this.visit_property_key(&it.key);
            walk::walk_function(this, &it.value, ScopeFlags::Function);
        });
    }

    fn visit_object_method_property(&mut self, it: &ObjectMethodProperty<'a>) {
        let named = match it.kind {
            ObjectMethodKind::Method => self.parse_method("", &it.key),
            ObjectMethodKind::Get => self.parse_method(bank::GET, &it.key),
            ObjectMethodKind::Set => self.parse_method(bank::SET, &it.key),
        };
        self.parse_scope(Some(named), None, it.span, |this| {
            this.visit_property_key(&it.key);
            walk::walk_function(this, &it.value, ScopeFlags::Function);
        });
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        self.visit_property_key(&it.key);
        self.bound = (!it.shorthand).then(|| Binding::of(&self.parse_key(&it.key)));
        self.visit_expression(&it.value);
    }

    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        self.visit_decorators(&it.decorators);
        self.visit_property_key(&it.key);
        if let Some(value) = &it.value {
            self.bound = Some(Binding::of(&self.parse_key(&it.key)));
            self.visit_expression(value);
        }
    }

    fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
        self.visit_decorators(&it.decorators);
        self.visit_property_key(&it.key);
        if let Some(value) = &it.value {
            self.bound = Some(Binding::of(&self.parse_key(&it.key)));
            self.visit_expression(value);
        }
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        self.visit_binding_pattern(&it.id);
        if let Some(init) = &it.init {
            self.bound = match &it.id {
                BindingPattern::BindingIdentifier(found) => Some(Binding::of(&found.name)),
                _ => None,
            };
            self.visit_expression(init);
        }
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        self.parse_count(u32::from(it.operator.to_logical_operator().is_some()));
        self.visit_assignment_target(&it.left);
        self.bound = it.operator.is_assign().then(|| self.parse_target(&it.left)).flatten();
        self.visit_expression(&it.right);
    }

    fn visit_export_default_declaration(&mut self, it: &ExportDefaultDeclaration<'a>) {
        match &it.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(_) => self.exported = Some(it.span.start),
            ExportDefaultDeclarationKind::ClassDeclaration(_)
            | ExportDefaultDeclarationKind::TSInterfaceDeclaration(_) => {}
            _ => self.bound = Some(Binding::of(bank::DEFAULT)),
        }
        walk::walk_export_default_declaration(self, it);
        self.bound = None;
    }

    fn visit_ts_export_assignment(&mut self, it: &TSExportAssignment<'a>) {
        self.bound = Some(Binding::of(bank::DEFAULT));
        self.visit_expression(&it.expression);
    }

    fn visit_export_declaration(&mut self, it: &ExportDeclaration<'a>) {
        self.exported = matches!(it.declaration, Declaration::FunctionDeclaration(_)).then_some(it.span.start);
        walk::walk_export_declaration(self, it);
    }

    fn visit_class(&mut self, it: &Class<'a>) {
        let bound = self.bound.take();
        let owner = it.id.as_ref().map(|id| id.name.to_string()).or(bound.map(|b| b.name));
        self.parse_owner(owner.as_deref(), true, |this| walk::walk_class(this, it));
    }

    fn visit_object_expression(&mut self, it: &ObjectExpression<'a>) {
        let owner = self.bound.take().map(|bound| bound.name);
        self.parse_owner(owner.as_deref(), false, |this| walk::walk_object_expression(this, it));
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        self.visit_expression(&it.callee);
        for argument in &it.arguments {
            self.call = self.parse_callback(it, argument);
            self.visit_argument(argument);
            self.call = None;
        }
        if let (Expression::Identifier(callee), Some(first)) = (&it.callee, it.arguments.first()) {
            (callee.name == bank::REQUIRE)
                .then(|| first.as_expression().map(|expression| self.parse_specifier(expression)));
        }
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        self.parse_specifier(&it.source);
        walk::walk_import_expression(self, it);
    }

    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        self.parse_import(&it.source.value.display().to_string());
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.parse_import(&it.source.value.display().to_string());
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        self.parse_import(&it.source.value.display().to_string());
    }

    fn visit_ts_import_equals_declaration(&mut self, it: &TSImportEqualsDeclaration<'a>) {
        if let TSModuleReference::ExternalModuleReference(found) = &it.module_reference {
            self.parse_import(&found.expression.value.display().to_string());
        }
    }

    fn visit_if_statement(&mut self, it: &IfStatement<'a>) {
        let chained = std::mem::take(&mut self.chained);
        self.parse_count(1);
        self.parse_block(!chained, |this| {
            this.visit_expression(&it.test);
            this.visit_statement(&it.consequent);
            if let Some(alternate) = &it.alternate {
                this.chained = matches!(alternate, Statement::IfStatement(_));
                this.visit_statement(alternate);
            }
        });
    }

    fn visit_for_statement(&mut self, it: &ForStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| walk::walk_for_statement(this, it));
    }

    fn visit_for_in_statement(&mut self, it: &ForInStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| walk::walk_for_in_statement(this, it));
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| walk::walk_for_of_statement(this, it));
    }

    fn visit_while_statement(&mut self, it: &WhileStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| walk::walk_while_statement(this, it));
    }

    fn visit_do_while_statement(&mut self, it: &DoWhileStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| walk::walk_do_while_statement(this, it));
    }

    fn visit_switch_statement(&mut self, it: &SwitchStatement<'a>) {
        self.parse_block(true, |this| walk::walk_switch_statement(this, it));
    }

    fn visit_try_statement(&mut self, it: &TryStatement<'a>) {
        self.parse_block(true, |this| walk::walk_try_statement(this, it));
    }

    fn visit_with_statement(&mut self, it: &WithStatement<'a>) {
        self.parse_block(true, |this| walk::walk_with_statement(this, it));
    }

    fn visit_switch_case(&mut self, it: &SwitchCase<'a>) {
        self.parse_count(u32::from(it.test.is_some()));
        walk::walk_switch_case(self, it);
    }

    fn visit_catch_clause(&mut self, it: &CatchClause<'a>) {
        self.parse_count(1);
        walk::walk_catch_clause(self, it);
    }

    fn visit_conditional_expression(&mut self, it: &ConditionalExpression<'a>) {
        self.parse_count(1);
        walk::walk_conditional_expression(self, it);
    }

    fn visit_logical_expression(&mut self, it: &LogicalExpression<'a>) {
        self.parse_count(1);
        walk::walk_logical_expression(self, it);
    }
}

/// Which family of files a resolution pass looks for: TypeScript sources first, plain scripts after.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Typed,
    Plain,
}

/// The patterns of `paths` with the targets each maps to.
type Patterns = Vec<(String, Vec<String>)>;

/// The compiler options that decide where a bare specifier lands.
#[derive(Default)]
struct Options {
    /// Directory every `paths` target is relative to when no `baseUrl` is set, and the patterns.
    paths: Option<(String, Patterns)>,
    base: Option<String>,
}

impl Options {
    /// These options with the ones `over` sets replacing them.
    fn under(self, over: Self) -> Self {
        Self {
            paths: over.paths.or(self.paths),
            base: over.base.or(self.base),
        }
    }
}

/// A JavaScript or TypeScript project: configurations and package entries read once, imports resolved over the tree.
struct Project<'a> {
    tree: &'a Tree,
    options: HashMap<String, Options>,
    entries: HashMap<String, String>,
}

impl Script {
    /// Lines as Archify counts them: terminators split, a final one adds none, the empty text has none.
    fn parse_loc(text: &str) -> u32 {
        let bytes = text.as_bytes();
        let breaks = bytes
            .iter()
            .enumerate()
            .filter(|&(i, &b)| b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n')))
            .count();
        let trailing = usize::from(text.ends_with(['\n', '\r']));
        u32::try_from((breaks + 1 - trailing) * usize::from(!text.is_empty())).unwrap_or(u32::MAX)
    }

    /// A number as JavaScript prints it, as far as a literal key needs.
    fn parse_number(value: f64) -> String {
        value.to_string()
    }

    /// A string as `JSON.stringify` writes it.
    fn parse_json(text: &str) -> String {
        let escaped = text.chars().map(|c| match c {
            '"' => "\\\"".to_owned(),
            '\\' => "\\\\".to_owned(),
            '\n' => "\\n".to_owned(),
            '\r' => "\\r".to_owned(),
            '\t' => "\\t".to_owned(),
            '\u{8}' => "\\b".to_owned(),
            '\u{c}' => "\\f".to_owned(),
            c if c < ' ' => format!("\\u{:04x}", u32::from(c)),
            c => c.to_string(),
        });
        format!("\"{}\"", escaped.collect::<String>())
    }

    /// `text` cut to `most` characters, the last one an ellipsis, when it is longer.
    fn parse_clip(text: &str, most: usize) -> String {
        if text.chars().count() > most {
            text.chars().take(most - 1).chain([bank::ELLIPSIS]).collect()
        } else {
            text.to_owned()
        }
    }

    /// The tree text with comments and trailing commas removed: what a `tsconfig` is, as plain JSON.
    fn scope_jsonc(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        let mut quoted = false;
        while let Some(c) = chars.next() {
            match (quoted, c, chars.peek().copied()) {
                (true, '\\', next) => {
                    out.push(c);
                    out.extend(next);
                    chars.next();
                }
                (true, '"', _) => {
                    quoted = false;
                    out.push(c);
                }
                (false, '"', _) => {
                    quoted = true;
                    out.push(c);
                }
                (false, '/', Some('/')) => {
                    chars.by_ref().find(|&n| n == '\n');
                    out.push('\n');
                }
                (false, '/', Some('*')) => {
                    chars.next();
                    let mut last = ' ';
                    chars
                        .by_ref()
                        .find(|&n| std::mem::replace(&mut last, n) == '*' && n == '/');
                }
                (false, '}' | ']', _) => {
                    let kept = out.trim_end().len();
                    out.truncate(if out[..kept].ends_with(',') {
                        kept - 1
                    } else {
                        out.len()
                    });
                    out.push(c);
                }
                _ => out.push(c),
            }
        }
        out
    }

    /// `dir` joined with a relative path, normalised; `None` when it leaves the tree or is rooted.
    fn scope_join(dir: &str, relative: &str) -> Option<String> {
        let mut parts = dir.split('/').filter(|part| !part.is_empty()).collect::<Vec<_>>();
        (!relative.starts_with('/')).then_some(())?;
        for part in relative.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                other => parts.push(other),
            }
        }
        Some(parts.join("/"))
    }

    fn scope_dir(path: &str) -> &str {
        path.rsplit_once('/').map_or("", |(dir, _)| dir)
    }

    /// The configuration an `extends` names, when it is a path to one the scan noted.
    fn scope_extends(tree: &Tree, dir: &str, specifier: &str) -> Option<String> {
        let joined = specifier
            .starts_with('.')
            .then(|| Self::scope_join(dir, specifier))
            .flatten()?;
        [joined.clone(), format!("{joined}.json")]
            .into_iter()
            .find(|path| tree.notes.contains_key(path))
    }

    /// A configuration's options, those it extends underneath.
    fn scope_config(tree: &Tree, path: &str, depth: usize) -> Options {
        let dir = Self::scope_dir(path);
        let Some(Value::Object(root)) = tree.notes.get(path).and_then(|text| {
            serde_json::from_str::<Value>(Self::scope_jsonc(text.trim_start_matches('\u{feff}')).as_str()).ok()
        }) else {
            return Options::default();
        };
        let parents = match root.get("extends") {
            Some(Value::String(one)) => vec![one.as_str()],
            Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        let inherited = parents
            .into_iter()
            .filter(|_| depth < 8)
            .filter_map(|parent| Self::scope_extends(tree, dir, parent))
            .fold(Options::default(), |acc, parent| {
                acc.under(Self::scope_config(tree, &parent, depth + 1))
            });
        let compiler = root.get("compilerOptions").and_then(Value::as_object);
        let base = compiler
            .and_then(|options| options.get("baseUrl"))
            .and_then(Value::as_str)
            .and_then(|base| Self::scope_join(dir, base));
        let paths = compiler
            .and_then(|options| options.get("paths"))
            .and_then(Value::as_object)
            .map(|paths| {
                let patterns = paths
                    .iter()
                    .map(|(pattern, targets)| {
                        let targets = targets.as_array().into_iter().flatten().filter_map(Value::as_str);
                        (pattern.clone(), targets.map(str::to_owned).collect())
                    })
                    .collect();
                (dir.to_owned(), patterns)
            });
        inherited.under(Options { paths, base })
    }

    /// The path a package names as its entry, relative to its directory.
    fn scope_entry(text: &str) -> Option<String> {
        let Value::Object(root) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()? else {
            return None;
        };
        bank::ENTRIES
            .iter()
            .find_map(|field| root.get(*field).and_then(Value::as_str))
            .map(str::to_owned)
    }

    /// The key of the module a file belongs to when it sits under a source root: the root, or its first folder.
    fn scope_source(path: &str) -> Option<&str> {
        let dir = Self::scope_dir(path);
        let root = format!("/{}", bank::SOURCE);
        match (dir.ends_with(&root), dir.rfind(&format!("{root}/"))) {
            (true, _) => Some(dir),
            (false, Some(at)) => {
                let below = at + root.len() + 1;
                Some(dir[below..].find('/').map_or(dir, |next| &dir[..below + next]))
            }
            (false, None) => None,
        }
    }
}

impl Language for Script {
    fn extensions(&self) -> &'static [&'static str] {
        bank::EXTENSIONS
    }

    fn manifests(&self) -> &'static [&'static str] {
        bank::MANIFESTS
    }

    fn parse(&self, source: &Source) -> Facts {
        let allocator = Allocator::default();
        let kind = SourceType::from_path(&source.path).unwrap_or_default();
        let options = ParseOptions {
            allow_return_outside_function: true,
            ..ParseOptions::default()
        };
        let parsed = Parser::new(&allocator, &source.text, kind)
            .with_options(options)
            .parse();
        let lines = Lines::of(&source.text);
        let mut collect = Collect {
            text: &source.text,
            lines: &lines,
            facts: Facts {
                loc: Self::parse_loc(&source.text),
                ..Facts::default()
            },
            prefix: String::new(),
            inside: false,
            seen: HashMap::new(),
            frames: Vec::new(),
            bound: None,
            call: None,
            exported: None,
            chained: false,
        };
        collect.visit_program(&parsed.program);
        collect.facts
    }

    fn scope<'a>(&'a self, tree: &'a Tree, _files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        let named = |name: &str| {
            tree.notes
                .keys()
                .filter(move |path| path.rsplit('/').next() == Some(name))
                .map(String::as_str)
                .collect::<Vec<_>>()
        };
        let mut options = HashMap::new();
        for path in bank::CONFIGS.iter().flat_map(|name| named(name)) {
            options
                .entry(Self::scope_dir(path).to_owned())
                .or_insert_with(|| Self::scope_config(tree, path, 0));
        }
        let entries = named(bank::PACKAGE)
            .into_iter()
            .filter_map(|path| {
                let text = tree.notes.get(path)?;
                Some((Self::scope_dir(path).to_owned(), Self::scope_entry(text)?))
            })
            .collect();
        Box::new(Project { tree, options, entries })
    }
}

impl Project<'_> {
    /// The extensions tried for an original one, in a pass.
    fn resolve_extensions(original: &str, pass: Pass) -> &'static [&'static str] {
        bank::SUBSTITUTES
            .iter()
            .find(|(originals, ..)| originals.contains(&original))
            .map_or(&[][..], |(_, typed, plain)| match pass {
                Pass::Typed => typed,
                Pass::Plain => plain,
            })
    }

    /// A path split into what precedes a known extension and the extension.
    fn resolve_split(path: &str) -> Option<(&str, &str)> {
        bank::SUBSTITUTES
            .iter()
            .flat_map(|(originals, ..)| originals.iter().copied())
            .filter(|original| !original.is_empty() && path.ends_with(original))
            .max_by_key(|original| original.len())
            .map(|original| path.split_at(path.len() - original.len()))
    }

    /// The first of `stem` plus each extension tried for `original` that is in the tree.
    fn resolve_try(&self, stem: &str, original: &str, pass: Pass) -> Option<String> {
        Self::resolve_extensions(original, pass)
            .iter()
            .map(|extension| format!("{stem}{extension}"))
            .find(|path| self.tree.files.contains(path))
    }

    /// The file a path names: with its extension replaced (`./a.js` for `a.ts`), then with one added.
    fn resolve_file(&self, path: &str, pass: Pass) -> Option<String> {
        Self::resolve_split(path)
            .and_then(|(stem, original)| self.resolve_try(stem, original, pass))
            .or_else(|| self.resolve_try(path, "", pass))
    }

    /// Whether an existing file is of the pass's family.
    fn resolve_family(path: &str, pass: Pass) -> bool {
        Self::resolve_split(path).is_some_and(|(_, original)| {
            bank::SUBSTITUTES.iter().any(|(originals, typed, plain)| {
                originals.contains(&original)
                    && match pass {
                        Pass::Typed => typed.iter().any(|e| path.ends_with(e)),
                        Pass::Plain => plain.iter().any(|e| path.ends_with(e)),
                    }
            })
        })
    }

    /// The entry a directory's package names, then its index.
    fn resolve_directory(&self, dir: &str, pass: Pass) -> Option<String> {
        let named = self
            .entries
            .get(dir)
            .and_then(|entry| Script::scope_join(dir, entry))
            .and_then(|entry| {
                Some(entry.clone())
                    .filter(|path| self.tree.files.contains(path) && Self::resolve_family(path, pass))
                    .or_else(|| self.resolve_file(&entry, pass))
                    .or_else(|| self.resolve_index(&entry, pass))
            });
        named.or_else(|| self.resolve_index(dir, pass))
    }

    fn resolve_index(&self, dir: &str, pass: Pass) -> Option<String> {
        let index = Script::scope_join(dir, bank::INDEX)?;
        self.resolve_file(&index, pass)
    }

    /// A candidate path as a file, else as a directory.
    fn resolve_load(&self, candidate: &str, directory: bool, pass: Pass) -> Option<String> {
        (!directory)
            .then(|| self.resolve_file(candidate, pass))
            .flatten()
            .or_else(|| self.resolve_directory(candidate, pass))
    }

    /// The pattern a specifier matches: an exact one, else the longest prefix among the starred.
    fn resolve_pattern<'p>(patterns: &'p [(String, Vec<String>)], specifier: &str) -> Option<(&'p [String], String)> {
        patterns
            .iter()
            .find(|(pattern, _)| pattern == specifier)
            .map(|(_, targets)| (targets.as_slice(), String::new()))
            .or_else(|| {
                patterns
                    .iter()
                    .filter_map(|(pattern, targets)| {
                        let (prefix, suffix) = pattern.split_once('*')?;
                        let middle = specifier
                            .strip_prefix(prefix)
                            .and_then(|rest| rest.strip_suffix(suffix))?;
                        Some((prefix.len(), targets.as_slice(), middle.to_owned()))
                    })
                    .max_by_key(|(prefix, ..)| *prefix)
                    .map(|(_, targets, middle)| (targets, middle))
            })
    }

    /// A bare specifier through the nearest configuration: `paths`, then `baseUrl`.
    fn resolve_bare(&self, specifier: &str, from: &str, pass: Pass) -> Option<String> {
        let options = std::iter::successors(Some(Script::scope_dir(from)), |dir| {
            (!dir.is_empty()).then(|| Script::scope_dir(dir))
        })
        .find_map(|dir| self.options.get(dir))?;
        let through_paths = options.paths.as_ref().and_then(|(dir, patterns)| {
            let (targets, middle) = Self::resolve_pattern(patterns, specifier)?;
            let base = options.base.as_deref().unwrap_or(dir);
            targets.iter().find_map(|target| {
                let path = Script::scope_join(base, &target.replacen('*', &middle, 1))?;
                self.resolve_load(&path, target.ends_with('/'), pass)
            })
        });
        through_paths.or_else(|| {
            let base = options.base.as_deref()?;
            self.resolve_load(&Script::scope_join(base, specifier)?, false, pass)
        })
    }

    fn resolve_pass(&self, specifier: &str, from: &str, pass: Pass) -> Option<String> {
        let relative = specifier.starts_with("./") || specifier.starts_with("../") || [".", ".."].contains(&specifier);
        if !relative {
            return self.resolve_bare(specifier, from, pass);
        }
        let candidate = Script::scope_join(Script::scope_dir(from), specifier)?;
        let directory = specifier.ends_with(['/', '.']);
        self.resolve_load(&candidate, directory, pass)
    }
}

impl Scope for Project<'_> {
    fn module(&self, path: &str) -> Option<(String, String)> {
        Script::scope_source(path).map(|key| (key.to_owned(), key.to_owned()))
    }

    /// The one file a specifier names, trying TypeScript sources before plain scripts.
    fn resolve(&self, import: &Import, from: &str) -> Vec<String> {
        [Pass::Typed, Pass::Plain]
            .into_iter()
            .find_map(|pass| self.resolve_pass(&import.module, from, pass))
            .into_iter()
            .collect()
    }
}
