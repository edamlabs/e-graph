//! C and C++, which share one walk: a grammar's table of the node kinds that make a path, a level or a scope.
//!
//! Measures follow Archify's libclang extractor (`extract/cpp/extract.py` @ 694919b8, `branches`/`nesting_kinds`);
//! the kinds are the node names of `tree-sitter-c` and `tree-sitter-cpp`, and a kind a grammar lacks never matches.

use tree_sitter::Language;

/// What differs between the two grammars; everything else is shared.
pub struct Table {
    pub language: fn() -> Language,
    /// Nodes that add one path.
    pub branches: &'static [&'static str],
    /// Nodes that deepen what is below them: the branches but `case`, and the switch.
    pub deepens: &'static [&'static str],
    /// Nodes measured as nothing: a lambda's body belongs to no function.
    pub opaque: &'static [&'static str],
    /// Nodes whose name qualifies the functions defined inside them.
    pub scopes: &'static [&'static str],
    pub extensions: &'static [&'static str],
}

/// The parameter list that is no parameter: `f(void)`.
pub const VOID: &str = "void";
pub const SEPARATOR: &str = "::";
/// The entry point, and the words that decide a visibility.
pub const MAIN: &str = "main";
pub const STATIC: &str = "static";
pub const PROTECTED: &str = "protected";
pub const PRIVATE: &str = "private";
/// Nodes whose body holds members: a `class` defaults to private, the others to public.
pub const CLASSES: &[&str] = &[kind::CLASS, kind::STRUCT, kind::UNION];

pub const C: Table = Table {
    language: || tree_sitter_c::LANGUAGE.into(),
    branches: &[
        kind::IF,
        kind::FOR,
        kind::WHILE,
        kind::DO,
        kind::CASE,
        kind::CONDITIONAL,
    ],
    deepens: &[
        kind::IF,
        kind::FOR,
        kind::WHILE,
        kind::DO,
        kind::CONDITIONAL,
        kind::SWITCH,
    ],
    opaque: &[],
    scopes: &[],
    extensions: &["c", "h"],
};

pub const CPP: Table = Table {
    language: || tree_sitter_cpp::LANGUAGE.into(),
    branches: &[
        kind::IF,
        kind::FOR,
        kind::WHILE,
        kind::DO,
        kind::CASE,
        kind::CATCH,
        kind::CONDITIONAL,
    ],
    deepens: &[
        kind::IF,
        kind::FOR,
        kind::WHILE,
        kind::DO,
        kind::CATCH,
        kind::CONDITIONAL,
        kind::SWITCH,
    ],
    opaque: &[kind::LAMBDA],
    scopes: &[kind::NAMESPACE, kind::CLASS, kind::STRUCT, kind::UNION],
    extensions: &["cc", "cpp", "cxx", "hh", "hpp", "hxx", "inl", "ipp", "tcc", "tpp"],
};

/// Declarators that only wrap the one carrying the name: `*f(...)`, `&f(...)`, `(f)(...)`.
pub const WRAPPERS: &[&str] = &[
    kind::POINTER,
    kind::REFERENCE,
    kind::PARENTHESIZED,
    kind::ATTRIBUTED,
    kind::BLOCK_POINTER,
];

/// Node kinds the walk tells apart.
pub mod kind {
    pub const FUNCTION: &str = "function_definition";
    pub const FUNCTION_DECLARATOR: &str = "function_declarator";
    pub const CONVERSION: &str = "operator_cast";
    pub const POINTER: &str = "pointer_declarator";
    pub const REFERENCE: &str = "reference_declarator";
    pub const PARENTHESIZED: &str = "parenthesized_declarator";
    pub const ATTRIBUTED: &str = "attributed_declarator";
    pub const BLOCK_POINTER: &str = "block_pointer_declarator";
    pub const IF: &str = "if_statement";
    pub const FOR: &str = "for_statement";
    pub const WHILE: &str = "while_statement";
    pub const DO: &str = "do_statement";
    pub const CASE: &str = "case_statement";
    pub const CATCH: &str = "catch_clause";
    pub const CONDITIONAL: &str = "conditional_expression";
    pub const SWITCH: &str = "switch_statement";
    pub const LAMBDA: &str = "lambda_expression";
    pub const NAMESPACE: &str = "namespace_definition";
    pub const CLASS: &str = "class_specifier";
    pub const STRUCT: &str = "struct_specifier";
    pub const UNION: &str = "union_specifier";
    pub const FIELD_LIST: &str = "field_declaration_list";
    pub const TEMPLATE: &str = "template_declaration";
    pub const ACCESS: &str = "access_specifier";
    pub const STORAGE: &str = "storage_class_specifier";
    pub const TEMPLATE_TYPE: &str = "template_type";
    pub const INCLUDE: &str = "preproc_include";
    pub const QUOTED: &str = "string_literal";
    pub const ANGLED: &str = "system_lib_string";
    pub const COMMENT: &str = "comment";
    pub const IDENTIFIER: &str = "identifier";
    pub const FIELD_IDENTIFIER: &str = "field_identifier";
    pub const PARAMETERS: &str = "parameter_list";
}

/// Field names the walk reads.
pub mod field {
    pub const NAME: &str = "name";
    pub const BODY: &str = "body";
    pub const DECLARATOR: &str = "declarator";
    pub const PARAMETERS: &str = "parameters";
    pub const VALUE: &str = "value";
    pub const DEFAULT: &str = "default_value";
    pub const PATH: &str = "path";
    pub const TYPE: &str = "type";
}
