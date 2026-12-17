//! Java's own literals: its manifests, source-root layout, naming of what has no name, and the JDK types whose
//! member types Archify knows (`extract/java/{imports,functions}.mjs`, `graphs/module.mjs` @ 694919b8).

pub const MANIFESTS: &[&str] = &["pom.xml", "build.gradle", "build.gradle.kts"];
/// A conventional source root is `src/<set>/java`.
pub const SOURCE_ROOT: (&str, &str) = ("src", "java");
/// Label of the module of a build directory that is the scan root.
pub const ROOT_LABEL: &str = "(root)";
pub const STATIC_INITIALIZER: &str = "<static initializer>";
pub const INSTANCE_INITIALIZER: &str = "<instance initializer>";
pub const LOCALS: &str = "<locals>";
pub const VARARGS: &str = "...";
/// Annotation names, by last segment, that mark a test.
pub const TEST_ANNOTATIONS: &[&str] = &["Test", "ParameterizedTest", "RepeatedTest", "TestFactory"];
/// The entry point's name and the two spellings of its sole parameter, as `walk_signature` writes them.
pub const MAIN: &str = "main";
pub const MAIN_SIGNATURES: &[&str] = &["String[]", "String..."];
/// Separates the segments of a qualified annotation name.
pub const SEGMENT: char = '.';
/// Member type every enum inherits from `java.lang.Enum`.
pub const ENUM_MEMBER: &str = "EnumDesc";
/// Operators of `&&` and `||`, as the grammar names them.
pub const AND: &str = "&&";
pub const OR: &str = "||";
/// JDK supertypes and the member type names a subclass inherits from them (JDK 17, stable since 8).
pub const JDK_MEMBERS: &[(&str, &[&str])] = &[
    ("java.lang.Comparable", &[]),
    ("java.lang.Cloneable", &[]),
    ("java.lang.AutoCloseable", &[]),
    ("java.lang.Iterable", &[]),
    ("java.lang.Runnable", &[]),
    ("java.lang.Throwable", &[]),
    ("java.lang.Exception", &[]),
    ("java.lang.RuntimeException", &[]),
    ("java.lang.Error", &[]),
    ("java.lang.IllegalArgumentException", &[]),
    ("java.lang.IllegalStateException", &[]),
    ("java.lang.UnsupportedOperationException", &[]),
    ("java.io.Serializable", &[]),
    ("java.io.Closeable", &[]),
    ("java.io.IOException", &[]),
    ("java.util.Iterator", &[]),
    ("java.util.Collection", &[]),
    ("java.util.List", &[]),
    ("java.util.Set", &[]),
    ("java.util.EventListener", &[]),
    ("java.util.Map", &["Entry"]),
    ("java.util.concurrent.Callable", &[]),
];

/// Node kinds of `tree-sitter-java` the walks tell apart.
pub mod kind {
    pub const PACKAGE: &str = "package_declaration";
    pub const IMPORT: &str = "import_declaration";
    pub const ASTERISK: &str = "asterisk";
    pub const CLASS: &str = "class_declaration";
    pub const INTERFACE: &str = "interface_declaration";
    pub const ENUM: &str = "enum_declaration";
    pub const RECORD: &str = "record_declaration";
    pub const ANNOTATION_TYPE: &str = "annotation_type_declaration";
    pub const TYPES: &[&str] = &[CLASS, INTERFACE, ENUM, RECORD, ANNOTATION_TYPE];
    pub const BLOCK: &str = "block";
    pub const STATIC_INITIALIZER: &str = "static_initializer";
    pub const LAMBDA: &str = "lambda_expression";
    pub const METHOD: &str = "method_declaration";
    pub const CONSTRUCTOR: &str = "constructor_declaration";
    pub const COMPACT: &str = "compact_constructor_declaration";
    pub const FUNCTIONS: &[&str] = &[METHOD, CONSTRUCTOR, COMPACT];
    pub const CLASS_BODY: &str = "class_body";
    pub const ENUM_BODY: &str = "enum_body";
    pub const ENUM_MEMBERS: &str = "enum_body_declarations";
    pub const ENUM_CONSTANT: &str = "enum_constant";
    pub const FIELD: &str = "field_declaration";
    pub const CONSTANT: &str = "constant_declaration";
    pub const DECLARATOR: &str = "variable_declarator";
    pub const CREATION: &str = "object_creation_expression";
    pub const TYPE_PARAMETER: &str = "type_parameter";
    pub const TYPE_IDENTIFIER: &str = "type_identifier";
    pub const SCOPED_TYPE: &str = "scoped_type_identifier";
    pub const GENERIC: &str = "generic_type";
    pub const ANNOTATION: &str = "annotation";
    pub const MARKER: &str = "marker_annotation";
    pub const REFERENCE: &str = "method_reference";
    pub const FIELD_ACCESS: &str = "field_access";
    pub const IDENTIFIER: &str = "identifier";
    pub const SCOPED_IDENTIFIER: &str = "scoped_identifier";
    pub const MODIFIERS: &str = "modifiers";
    pub const SUPER_INTERFACES: &str = "super_interfaces";
    pub const EXTENDS_INTERFACES: &str = "extends_interfaces";
    pub const SUPERCLASS: &str = "superclass";
    pub const TYPE_LIST: &str = "type_list";
    pub const PARAMETER: &str = "formal_parameter";
    pub const SPREAD: &str = "spread_parameter";
    pub const FOR: &str = "for_statement";
    pub const ENHANCED_FOR: &str = "enhanced_for_statement";
    pub const WHILE: &str = "while_statement";
    pub const DO: &str = "do_statement";
    pub const IF: &str = "if_statement";
    pub const CATCH: &str = "catch_clause";
    pub const GUARD: &str = "guard";
    pub const SWITCH_LABEL: &str = "switch_label";
    pub const SWITCH: &str = "switch_expression";
    pub const TERNARY: &str = "ternary_expression";
    pub const BINARY: &str = "binary_expression";
    pub const TRY: &str = "try_statement";
    pub const TRY_RESOURCES: &str = "try_with_resources_statement";
    pub const SYNCHRONIZED: &str = "synchronized_statement";
    pub const LINE_COMMENT: &str = "line_comment";
    pub const BLOCK_COMMENT: &str = "block_comment";
    pub const NEW: &str = "new";
    pub const CASE: &str = "case";
    pub const STATIC: &str = "static";
    pub const PUBLIC: &str = "public";
    pub const PROTECTED: &str = "protected";
    pub const PRIVATE: &str = "private";
    /// Nodes whose body declares only local types (JLS 14.3).
    pub const LOCAL_SCOPES: &[&str] = &[METHOD, CONSTRUCTOR, COMPACT, LAMBDA, STATIC_INITIALIZER, BLOCK];
    /// Nodes that deepen the nesting of the function they sit in.
    pub const BLOCKS: &[&str] = &[
        FOR,
        ENHANCED_FOR,
        WHILE,
        DO,
        IF,
        SWITCH,
        TRY,
        TRY_RESOURCES,
        SYNCHRONIZED,
    ];
    /// Nodes that add one path.
    pub const PATHS: &[&str] = &[FOR, ENHANCED_FOR, WHILE, DO, IF, CATCH, GUARD, TERNARY];
}

/// Field names of `tree-sitter-java` the walks read.
pub mod field {
    pub const NAME: &str = "name";
    pub const BODY: &str = "body";
    pub const TYPE: &str = "type";
    pub const VALUE: &str = "value";
    pub const PARAMETERS: &str = "parameters";
    pub const DIMENSIONS: &str = "dimensions";
    pub const OPERATOR: &str = "operator";
    pub const INTERFACES: &str = "interfaces";
    pub const ALTERNATIVE: &str = "alternative";
}
