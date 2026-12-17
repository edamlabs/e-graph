//! One file parsed alone: the functions it defines, with Archify's measures, and the imports it makes.

use egraph_engine::Source;
use foldhash::{HashMap, HashMapExt};
use oxc_allocator::Allocator;
use oxc_ast::ast::{Argument, AssignmentTarget, CallExpression, Expression, PropertyKey};
use oxc_ast_visit::Visit;
use oxc_parser::{ParseOptions, Parser};
use oxc_span::{GetSpan, SourceType, Span};

use crate::adapters::script::Script;

use crate::bank::script as bank;
use crate::facts::{Facts, Flags, Function as Fact, Import, Kind, Run};

/// Line starts of a text, breaking on `\r\n`, `\r`, `\n` and the Unicode line and paragraph separators.
pub(crate) struct Lines(Vec<usize>);

impl Lines {
    pub(crate) fn of(text: &str) -> Self {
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
pub(crate) struct Binding {
    pub(crate) name: String,
    qual: String,
}

impl Binding {
    pub(crate) fn of(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            qual: name.to_owned(),
        }
    }
}

/// The measures of the function being walked; a class has one too, whose counts nobody reads.
pub(crate) struct Frame {
    complexity: u32,
    nesting: u32,
    pub(crate) depth: u32,
}

/// Every function and import of a file, with the measures of each function.
pub(crate) struct Collect<'s> {
    pub(crate) text: &'s str,
    lines: &'s Lines,
    pub(crate) facts: Facts,
    pub(crate) prefix: String,
    inside: bool,
    seen: HashMap<String, u32>,
    frames: Vec<Frame>,
    /// Name the parent gives the expression about to be visited; only the visit of that expression takes it.
    pub(crate) bound: Option<Binding>,
    /// Label of the call a callback is an argument of; only the visit of that callback takes it.
    pub(crate) call: Option<String>,
    /// Where the `export` of the declaration about to be visited starts.
    pub(crate) exported: Option<u32>,
    /// The `if` about to be visited is the `else` of another.
    pub(crate) chained: bool,
    /// When the code being walked runs.
    run: Run,
    /// The file only declares types: everything it imports is for the type checker.
    declaration: bool,
}

impl Collect<'_> {
    /// The facts of one file.
    pub(crate) fn of(source: &Source) -> Facts {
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
                loc: Facts::loc_of(&source.text),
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
            run: Run::default(),
            declaration: bank::DECLARATIONS.iter().any(|suffix| source.path.ends_with(suffix)),
        };
        collect.visit_program(&parsed.program);
        collect.facts
    }

    fn parse_text(&self, span: Span) -> &str {
        self.text
            .get(span.start as usize..span.end as usize)
            .unwrap_or_default()
    }

    pub(crate) fn parse_count(&mut self, paths: u32) {
        self.frames
            .last_mut()
            .iter_mut()
            .for_each(|frame| frame.complexity += paths);
    }

    pub(crate) fn parse_block(&mut self, deeper: bool, walk: impl FnOnce(&mut Self)) {
        let step = u32::from(deeper);
        self.frames.last_mut().iter_mut().for_each(|frame| {
            frame.depth += step;
            frame.nesting = frame.nesting.max(frame.depth);
        });
        walk(self);
        self.frames.last_mut().iter_mut().for_each(|frame| frame.depth -= step);
    }

    /// A class or a bound object: its name prefixes what it holds.
    pub(crate) fn parse_owner(&mut self, owner: Option<&str>, frame: bool, walk: impl FnOnce(&mut Self)) {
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
    pub(crate) fn parse_scope(
        &mut self,
        named: Option<Binding>,
        call: Option<String>,
        span: Span,
        walk: impl FnOnce(&mut Self),
    ) {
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
            ..Default::default()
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
    pub(crate) fn parse_key(&self, key: &PropertyKey<'_>) -> String {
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
    pub(crate) fn parse_target(&self, left: &AssignmentTarget<'_>) -> Option<Binding> {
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
    pub(crate) fn parse_callback(&self, call: &CallExpression<'_>, argument: &Argument<'_>) -> Option<String> {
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

    /// A class field initializer runs at construction, unless it is static.
    pub(crate) fn parse_field(is_static: bool) -> fn(Run) -> Run {
        let by_static: [fn(Run) -> Run; 2] = [Run::lazily, std::convert::identity];
        by_static[usize::from(is_static)]
    }

    /// Code that is behind a branch when `guarded`, as written otherwise.
    pub(crate) fn parse_guard(guarded: bool) -> fn(Run) -> Run {
        let by_guard: [fn(Run) -> Run; 2] = [std::convert::identity, Run::conditionally];
        by_guard[usize::from(guarded)]
    }

    /// Walk `walk` as `apply` says it runs: later, or behind a branch.
    pub(crate) fn parse_run(&mut self, apply: fn(Run) -> Run, walk: impl FnOnce(&mut Self)) {
        let outer = self.run;
        self.run = apply(outer);
        walk(self);
        self.run = outer;
    }

    /// An import of `kind`; only a `require` is ever conditional: the other forms sit at the top of a module or are
    /// awaited.
    pub(crate) fn parse_import(&mut self, specifier: &str, kind: Kind, type_only: bool) {
        self.facts.imports.push(Import {
            level: 0,
            module: specifier.to_owned(),
            names: Vec::new(),
            flags: Flags {
                kind,
                run: Run {
                    lazy: self.run.lazy,
                    conditional: self.run.conditional && kind == Kind::Require,
                },
                type_only: type_only || self.declaration,
                implicit: false,
            },
        });
    }

    /// A string, or a template without substitutions: the only specifiers that name a module.
    pub(crate) fn parse_specifier(&mut self, expression: &Expression<'_>, kind: Kind) {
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
            self.parse_import(&specifier, kind, false);
        }
    }

    pub(crate) fn parse_method(&mut self, kind: &str, key: &PropertyKey<'_>) -> Binding {
        Binding::of(&format!("{kind}{}", self.parse_key(key)))
    }
}

impl Script {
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
}
