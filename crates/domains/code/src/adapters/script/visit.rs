//! The walk over a file's syntax tree: what each node adds to the functions and imports collected.

use oxc_ast::ast::ImportDeclarationSpecifier;
use oxc_ast::ast::{
    AccessorProperty, ArrowFunctionExpression, AssignmentExpression, BindingPattern, CallExpression, CatchClause,
    Class, ConditionalExpression, Declaration, DoWhileStatement, ExportAllDeclaration, ExportDeclaration,
    ExportDefaultDeclaration, ExportDefaultDeclarationKind, ExportFromDeclaration, ExportNamedDeclaration, Expression,
    ForInStatement, ForOfStatement, ForStatement, Function, FunctionType, IfStatement, ImportDeclaration,
    ImportExpression, LogicalExpression, MethodDefinition, MethodDefinitionKind, ModuleExportName, ObjectExpression,
    ObjectMethodKind, ObjectMethodProperty, ObjectProperty, PropertyDefinition, Statement, SwitchStatement,
    TSExportAssignment, TSImportEqualsDeclaration, TSModuleReference, TSType, TryStatement, VariableDeclarator,
    WhileStatement, WithStatement,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::Span;
use oxc_syntax::scope::ScopeFlags;

use crate::adapters::script::parse::{Binding, Body, Collect, Member};
use crate::bank::script as bank;
use crate::facts::{Kind, Run};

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
        let public = exported.is_some() || bound.as_ref().is_some_and(|found| found.exported);
        let named = match (&it.id, it.r#type) {
            (Some(id), _) => Some(Binding::of(&id.name).exporting(public)),
            (None, FunctionType::FunctionDeclaration) => Some(Binding::of(bank::DEFAULT).exporting(public)),
            (None, _) => bound,
        };
        let span = Span::new(exported.unwrap_or(it.span.start), it.span.end);
        self.parse_scope(named, call, span, it.r#async, |this| {
            this.parse_run(Run::lazily, |this| walk::walk_function(this, it, flags));
        });
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        let (bound, call) = (self.bound.take(), self.call.take());
        self.parse_scope(bound, call, it.span, it.r#async, |this| {
            this.parse_run(Run::lazily, |this| walk::walk_arrow_function_expression(this, it));
        });
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        if it.value.body.is_none() {
            return;
        }
        let mut named = match it.kind {
            MethodDefinitionKind::Constructor => Binding::of(bank::CONSTRUCTOR),
            MethodDefinitionKind::Get => self.parse_method(bank::GET, &it.key),
            MethodDefinitionKind::Set => self.parse_method(bank::SET, &it.key),
            MethodDefinitionKind::Method => self.parse_method("", &it.key),
        };
        named.member = Some(Member {
            visibility: Self::parse_access(&it.key, it.accessibility),
            decorators: self.parse_decorators(&it.decorators),
        });
        self.parse_scope(Some(named), None, it.span, it.value.r#async, |this| {
            this.visit_decorators(&it.decorators);
            this.visit_property_key(&it.key);
            this.parse_run(Run::lazily, |this| {
                walk::walk_function(this, &it.value, ScopeFlags::Function);
            });
        });
    }

    fn visit_object_method_property(&mut self, it: &ObjectMethodProperty<'a>) {
        let named = match it.kind {
            ObjectMethodKind::Method => self.parse_method("", &it.key),
            ObjectMethodKind::Get => self.parse_method(bank::GET, &it.key),
            ObjectMethodKind::Set => self.parse_method(bank::SET, &it.key),
        };
        self.parse_scope(Some(named), None, it.span, it.value.r#async, |this| {
            this.visit_property_key(&it.key);
            this.parse_run(Run::lazily, |this| {
                walk::walk_function(this, &it.value, ScopeFlags::Function);
            });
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
            self.bound = Some(self.parse_field_binding(&it.key, it.accessibility, &it.decorators));
            self.parse_run(Self::parse_field(it.r#static), |this| this.visit_expression(value));
        }
    }

    fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
        self.visit_decorators(&it.decorators);
        self.visit_property_key(&it.key);
        if let Some(value) = &it.value {
            self.bound = Some(self.parse_field_binding(&it.key, it.accessibility, &it.decorators));
            self.parse_run(Self::parse_field(it.r#static), |this| this.visit_expression(value));
        }
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        self.visit_binding_pattern(&it.id);
        if let Some(init) = &it.init {
            self.bound = match &it.id {
                BindingPattern::BindingIdentifier(found) => {
                    Some(Binding::of(&found.name).exporting(self.export.is_some()))
                }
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
            ExportDefaultDeclarationKind::Identifier(found) => {
                self.clause.insert(found.name.to_string());
            }
            _ => self.bound = Some(Binding::of(bank::DEFAULT).exporting(true)),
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
        self.export = Some(it.span.start);
        walk::walk_export_declaration(self, it);
        self.export = None;
    }

    fn visit_export_named_declaration(&mut self, it: &ExportNamedDeclaration<'a>) {
        let locals = it.specifiers.iter().filter_map(|specifier| match &specifier.local {
            ModuleExportName::IdentifierReference(found) => Some(found.name.to_string()),
            _ => None,
        });
        self.clause.extend(locals);
    }

    fn visit_class(&mut self, it: &Class<'a>) {
        let bound = self.bound.take();
        let owner = it.id.as_ref().map(|id| id.name.to_string()).or(bound.map(|b| b.name));
        let body = self.body.replace(Body(owner.clone()));
        self.parse_owner(owner.as_deref(), true, |this| walk::walk_class(this, it));
        self.body = body;
    }

    fn visit_object_expression(&mut self, it: &ObjectExpression<'a>) {
        let owner = self.bound.take().map(|bound| bound.name);
        let body = self.body.take();
        self.parse_owner(owner.as_deref(), false, |this| walk::walk_object_expression(this, it));
        self.body = body;
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        self.visit_expression(&it.callee);
        for argument in &it.arguments {
            self.call = self.parse_callback(it, argument);
            self.visit_argument(argument);
            self.call = None;
        }
        if let (Expression::Identifier(callee), Some(first)) = (&it.callee, it.arguments.first()) {
            (callee.name == bank::REQUIRE).then(|| {
                first
                    .as_expression()
                    .map(|expression| self.parse_specifier(expression, Kind::Require))
            });
        }
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        self.parse_specifier(&it.source, Kind::Dynamic);
        walk::walk_import_expression(self, it);
    }

    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let named = it.specifiers.as_ref().is_some_and(|specifiers| {
            !specifiers.is_empty()
                && specifiers.iter().all(|specifier| {
                    matches!(specifier, ImportDeclarationSpecifier::ImportSpecifier(found) if found.import_kind.is_type())
                })
        });
        let typed = it.import_kind.is_type() || named;
        self.parse_import(&it.source.value.display().to_string(), Kind::Static, typed);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        let typed = it.export_kind.is_type();
        self.parse_import(&it.source.value.display().to_string(), Kind::Export, typed);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        let named = !it.specifiers.is_empty() && it.specifiers.iter().all(|specifier| specifier.export_kind.is_type());
        let typed = it.export_kind.is_type() || named;
        self.parse_import(&it.source.value.display().to_string(), Kind::Export, typed);
    }

    fn visit_ts_import_equals_declaration(&mut self, it: &TSImportEqualsDeclaration<'a>) {
        if let TSModuleReference::ExternalModuleReference(found) = &it.module_reference {
            let typed = it.import_kind.is_type();
            self.parse_import(&found.expression.value.display().to_string(), Kind::Require, typed);
        }
    }

    fn visit_if_statement(&mut self, it: &IfStatement<'a>) {
        let chained = std::mem::take(&mut self.chained);
        self.parse_count(1);
        self.parse_block(!chained, |this| {
            this.visit_expression(&it.test);
            this.parse_run(Run::conditionally, |this| {
                this.visit_statement(&it.consequent);
                if let Some(alternate) = &it.alternate {
                    this.chained = matches!(alternate, Statement::IfStatement(_));
                    this.visit_statement(alternate);
                }
            });
        });
    }

    fn visit_for_statement(&mut self, it: &ForStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| {
            it.init.iter().for_each(|init| this.visit_for_statement_init(init));
            it.test.iter().for_each(|test| this.visit_expression(test));
            this.parse_run(Run::conditionally, |this| {
                it.update.iter().for_each(|update| this.visit_expression(update));
            });
            let guarded = it.test.is_some();
            this.parse_run(Self::parse_guard(guarded), |this| this.visit_statement(&it.body));
        });
    }

    fn visit_for_in_statement(&mut self, it: &ForInStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| {
            this.parse_run(Run::conditionally, |this| this.visit_for_statement_left(&it.left));
            this.visit_expression(&it.right);
            this.parse_run(Run::conditionally, |this| this.visit_statement(&it.body));
        });
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| {
            this.parse_run(Run::conditionally, |this| this.visit_for_statement_left(&it.left));
            this.visit_expression(&it.right);
            this.parse_run(Run::conditionally, |this| this.visit_statement(&it.body));
        });
    }

    fn visit_while_statement(&mut self, it: &WhileStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| {
            this.visit_expression(&it.test);
            this.parse_run(Run::conditionally, |this| this.visit_statement(&it.body));
        });
    }

    fn visit_do_while_statement(&mut self, it: &DoWhileStatement<'a>) {
        self.parse_count(1);
        self.parse_block(true, |this| walk::walk_do_while_statement(this, it));
    }

    /// Everything after the first test runs only when a case is selected; the first test always runs.
    fn visit_switch_statement(&mut self, it: &SwitchStatement<'a>) {
        let first = it.cases.iter().position(|case| case.test.is_some());
        self.parse_block(true, |this| {
            this.visit_expression(&it.discriminant);
            for (at, case) in it.cases.iter().enumerate() {
                this.parse_count(u32::from(case.test.is_some()));
                case.test.iter().for_each(|test| {
                    this.parse_run(Self::parse_guard(first != Some(at)), |this| this.visit_expression(test));
                });
                this.parse_run(Self::parse_guard(first.is_some()), |this| {
                    case.consequent
                        .iter()
                        .for_each(|statement| this.visit_statement(statement));
                });
            }
        });
    }

    fn visit_try_statement(&mut self, it: &TryStatement<'a>) {
        self.parse_block(true, |this| walk::walk_try_statement(this, it));
    }

    fn visit_with_statement(&mut self, it: &WithStatement<'a>) {
        self.parse_block(true, |this| walk::walk_with_statement(this, it));
    }

    fn visit_catch_clause(&mut self, it: &CatchClause<'a>) {
        self.parse_count(1);
        self.parse_run(Run::conditionally, |this| walk::walk_catch_clause(this, it));
    }

    fn visit_conditional_expression(&mut self, it: &ConditionalExpression<'a>) {
        self.parse_count(1);
        self.visit_expression(&it.test);
        self.parse_run(Run::conditionally, |this| {
            this.visit_expression(&it.consequent);
            this.visit_expression(&it.alternate);
        });
    }

    fn visit_logical_expression(&mut self, it: &LogicalExpression<'a>) {
        self.parse_count(1);
        self.visit_expression(&it.left);
        self.parse_run(Run::conditionally, |this| this.visit_expression(&it.right));
    }
}
