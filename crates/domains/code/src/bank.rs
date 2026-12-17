//! Every literal of the code domain that means something: selection, kinds, markers, labels.
//!
//! Selection and kinds are Archify's defaults (`config/defaults.json` @ 694919b8), kept equal for parity.

/// Paths never read.
pub const EXCLUDE: &[&str] = &[
    "**/node_modules/**",
    "**/dist/**",
    "**/build/**",
    "**/target/**/*.java",
    "**/coverage/**",
    "**/venv/**",
    "**/venv-*/**",
    "**/.venv/**",
    "**/site-packages/**",
    "**/__pycache__/**",
    "**/.pytest_cache/**",
    "**/.git/**",
    "**/_archive/**",
    "**/*.d.ts",
];

/// Files that are tests: parsed, resolved against, left out of the graph.
pub const TEST: &[&str] = &[
    "**/test/**",
    "**/tests/**",
    "**/__tests__/**",
    "**/*.test.*",
    "**/*.spec.*",
    "**/test_*.py",
    "**/*_test.py",
    "**/conftest.py",
    "**/*_test.go",
    "**/{vitest,jest,playwright,cypress}.config.*",
    "**/vitest.workspace.*",
    "**/karma.conf.*",
];

/// Files that are generated or vendored: same treatment as tests.
pub const GENERATED: &[&str] = &[
    "**/generated-*",
    "**/*.generated.*",
    "**/vendor/**",
    "**/vendored/**",
    "**/third_party/**",
    "**/third-party/**",
];

/// File names that make their directory a package boundary.
pub const MARKERS: &[&str] = &["package.json", "pyproject.toml", "__init__.py"];

/// Directory segments a module key keeps.
pub const DEPTH: usize = 2;

/// Node labels, as the view gives them roles.
pub const MODULE: &str = "Module";
pub const FILE: &str = "File";
pub const FUNCTION: &str = "Function";

/// The module prop holding its short label: Archify breaks growth ties by it.
pub const LABEL: &str = "label";

/// The ordering relation.
pub const IMPORTS: &str = "imports";

/// Metric keys.
pub const LOC: &str = "loc";
pub const COMPLEXITY: &str = "complexity";
pub const ORDER: &str = "order";
pub const NESTING: &str = "nesting";
pub const LENGTH: &str = "length";

/// Go's own literals: its manifest, its selection (`go/build` at the host Archify runs on) and its file names.
pub mod go {
    /// The manifest whose `module` directive names the import path of the root package.
    pub const MANIFEST: &str = "go.mod";
    pub const DIRECTIVE: &str = "module";
    pub const SUFFIX: &str = ".go";
    pub const TEST_SUFFIX: &str = "_test";
    /// The import path that makes a file cgo, which Archify does not load.
    pub const CGO: &str = "C";
    /// A directory segment starting with one of these, or named one of `SKIPPED`, is not a package.
    pub const HIDDEN: &[char] = &['.', '_'];
    pub const SKIPPED: &[&str] = &["testdata", "vendor"];
    /// The constraint line, and the comment openers that may precede the package clause.
    pub const CONSTRAINT: &str = "//go:build";
    pub const LINE: &str = "//";
    pub const BLOCK: (&str, &str) = ("/*", "*/");
    /// Every `GOOS` and `GOARCH` a file name may end in (`go/build` `knownOS`, `knownArch`).
    pub const KNOWN_OS: &[&str] = &[
        "aix",
        "android",
        "darwin",
        "dragonfly",
        "freebsd",
        "hurd",
        "illumos",
        "ios",
        "js",
        "linux",
        "nacl",
        "netbsd",
        "openbsd",
        "plan9",
        "solaris",
        "wasip1",
        "windows",
        "zos",
    ];
    pub const KNOWN_ARCH: &[&str] = &[
        "386",
        "amd64",
        "amd64p32",
        "arm",
        "armbe",
        "arm64",
        "arm64be",
        "loong64",
        "mips",
        "mipsle",
        "mips64",
        "mips64le",
        "mips64p32",
        "mips64p32le",
        "ppc",
        "ppc64",
        "ppc64le",
        "riscv",
        "riscv64",
        "s390",
        "s390x",
        "sparc",
        "sparc64",
        "wasm",
    ];
    /// The tags true on the default target: linux/amd64, the gc toolchain, no cgo.
    pub const TAGS: &[&str] = &["linux", "amd64", "unix", "gc"];
    /// Release tags `go1.N` are true up to this minor.
    pub const RELEASE: (&str, u32) = ("go1.", 26);
    /// Operators of `&&` and `||`, as the grammar names them.
    pub const AND: &str = "&&";
    pub const OR: &str = "||";

    /// Node kinds of `tree-sitter-go` the walk tells apart.
    pub mod kind {
        pub const SOURCE: &str = "source_file";
        pub const FUNCTION: &str = "function_declaration";
        pub const METHOD_DECLARATION: &str = "method_declaration";
        pub const LITERAL: &str = "func_literal";
        pub const IF: &str = "if_statement";
        pub const FOR: &str = "for_statement";
        pub const EXPRESSION_SWITCH: &str = "expression_switch_statement";
        pub const TYPE_SWITCH: &str = "type_switch_statement";
        pub const SELECT: &str = "select_statement";
        pub const EXPRESSION_CASE: &str = "expression_case";
        pub const TYPE_CASE: &str = "type_case";
        pub const COMMUNICATION_CASE: &str = "communication_case";
        pub const BINARY: &str = "binary_expression";
        pub const INTERFACE: &str = "interface_type";
        pub const METHOD: &str = "method_elem";
        pub const TYPE_SPEC: &str = "type_spec";
        pub const TYPE_ALIAS: &str = "type_alias";
        pub const IMPORT: &str = "import_spec";
    }

    /// Field names of `tree-sitter-go` the walk reads.
    pub mod field {
        pub const NAME: &str = "name";
        pub const BODY: &str = "body";
        pub const RECEIVER: &str = "receiver";
        pub const TYPE: &str = "type";
        pub const PATH: &str = "path";
        pub const OPERATOR: &str = "operator";
    }
}

/// Rust: the cfg of the reference host (Linux on `x86_64`, as `rustc --print cfg` prints it) and the attribute list
/// Archify reads (`extract/rust/src/main.rs` @ 694919b8: `cfg_meta`, `builtin_attribute`).
pub mod rust {
    /// The manifest every crate carries.
    pub const MANIFEST: &str = "Cargo.toml";

    /// Default location of the library root, relative to the manifest directory.
    pub const LIB: &str = "src/lib.rs";
    /// Default location of the binary root named after the package.
    pub const MAIN: &str = "src/main.rs";
    /// Directory of the auto-discovered binaries.
    pub const BIN: &str = "src/bin";
    /// File of an auto-discovered binary kept in its own directory.
    pub const BIN_MAIN: &str = "main.rs";

    /// Module key of a target: manifest, kinds and name.
    pub const KEY: &str = "rust:";
    /// Module key of a file more than one target reaches.
    pub const SHARED: &str = "rust-shared-source:";

    /// What `rustc --print cfg` prints, spaces removed; a name alone or `key="value"`.
    pub const CFG: &[&str] = &[
        "debug_assertions",
        "overflow_checks",
        "panic=\"unwind\"",
        "target_abi=\"\"",
        "target_arch=\"x86_64\"",
        "target_endian=\"little\"",
        "target_env=\"gnu\"",
        "target_family=\"unix\"",
        "target_feature=\"fxsr\"",
        "target_feature=\"sse\"",
        "target_feature=\"sse2\"",
        "target_feature=\"x87\"",
        "target_has_atomic=\"16\"",
        "target_has_atomic=\"32\"",
        "target_has_atomic=\"64\"",
        "target_has_atomic=\"8\"",
        "target_has_atomic=\"ptr\"",
        "target_os=\"linux\"",
        "target_pointer_width=\"64\"",
        "target_thread_local",
        "target_vendor=\"unknown\"",
        "ub_checks",
        "unix",
    ];
    /// Plain names that are off unless the cfg lists them.
    pub const CFG_OFF: &[&str] = &["unix", "windows", "debug_assertions", "proc_macro"];
    /// Keys whose value is decided by the cfg alone.
    pub const CFG_KEYS: &[&str] = &[
        "target_arch",
        "target_endian",
        "target_env",
        "target_family",
        "target_feature",
        "target_has_atomic",
        "target_os",
        "target_pointer_width",
        "target_vendor",
        "target_abi",
    ];
    /// Attributes whose meaning is known: any other leaves its item's state open.
    pub const ATTRIBUTES: &[&str] = &[
        "cfg",
        "cfg_attr",
        "path",
        "doc",
        "inline",
        "cold",
        "deprecated",
        "must_use",
        "allow",
        "warn",
        "deny",
        "forbid",
        "expect",
        "test",
        "bench",
        "ignore",
        "should_panic",
        "repr",
        "derive",
        "non_exhaustive",
        "macro_use",
        "macro_export",
        "no_std",
        "no_main",
        "no_mangle",
        "export_name",
        "link_name",
        "link_section",
        "track_caller",
        "target_feature",
        "instruction_set",
        "automatically_derived",
        "unsafe",
        "clippy",
        "rustfmt",
        "diagnostic",
    ];

    /// Tags of the records a file declares (`<tag> <known> <path> [extra]`, see `adapters::rust`).
    pub const FN: &str = "fn";
    pub const TYPE: &str = "type";
    pub const OTHER: &str = "other";
    pub const MOD: &str = "mod";
    pub const FILE: &str = "file";
    pub const USE: &str = "use";
    pub const GLOB: &str = "glob";

    /// Where an import came from: a `use` item of a module, of a function body, or a `mod x;`.
    pub const LEVEL_USE: u32 = 0;
    pub const LEVEL_BODY: u32 = 1;
    pub const LEVEL_MOD: u32 = 2;
}

/// The script adapter (JavaScript and TypeScript): its files, manifests, names and resolution table.
pub mod script {
    /// Extensions it reads.
    pub const EXTENSIONS: &[&str] = &["js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx"];

    /// Files whose text it needs: package entries and compiler configurations.
    pub const MANIFESTS: &[&str] = &["package.json", "tsconfig.json", "jsconfig.json", "tsconfig.base.json"];

    /// The configurations a directory may hold, nearest-first by precedence.
    pub const CONFIGS: &[&str] = &["tsconfig.json", "jsconfig.json"];

    /// The package manifest, and the fields naming its entry, in precedence.
    pub const PACKAGE: &str = "package.json";
    pub const ENTRIES: &[&str] = &["types", "typings", "main"];

    /// Directory a source root is named by: its files are one module, and so is each folder below it.
    pub const SOURCE: &str = "src";

    /// Names of functions the way Archify spells them.
    pub const DEFAULT: &str = "default";
    pub const CONSTRUCTOR: &str = "constructor";
    pub const GET: &str = "get ";
    pub const SET: &str = "set ";
    pub const ANONYMOUS: &str = "<anonymous>";
    pub const LOCALS: &str = ".<locals>.";
    pub const CALLBACK: &str = "callback of";
    pub const ELLIPSIS: char = '\u{2026}';

    /// Longest label of a callback, of its literal, and of a callee told by its text.
    pub const LABEL: usize = 60;
    pub const LITERAL: usize = 40;
    pub const CALLEE: usize = 20;

    /// The call that loads a module by name.
    pub const REQUIRE: &str = "require";

    /// Per original extension: the extensions tried for it, typed files first, plain scripts after. `""` is a
    /// specifier without any.
    pub const SUBSTITUTES: &[(&[&str], &[&str], &[&str])] = &[
        (&["", ".ts", ".d.ts", ".js"], &[".ts", ".tsx"], &[".js", ".jsx"]),
        (&[".tsx", ".jsx"], &[".tsx", ".ts"], &[".jsx", ".js"]),
        (&[".mjs", ".mts", ".d.mts"], &[".mts"], &[".mjs"]),
        (&[".cjs", ".cts", ".d.cts"], &[".cts"], &[".cjs"]),
    ];

    /// The index a directory lands on when nothing else names it.
    pub const INDEX: &str = "index";
}

/// C and C++, which share one walk: a grammar's table of the node kinds that make a path, a level or a scope.
///
/// Measures follow Archify's libclang extractor (`extract/cpp/extract.py` @ 694919b8, `branches`/`nesting_kinds`);
/// the kinds are the node names of `tree-sitter-c` and `tree-sitter-cpp`, and a kind a grammar lacks never matches.
pub mod cpp {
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

    /// An include written with quotes is relative to its file first: `Import::level` 1; with angles, 0.
    pub const QUOTED: u32 = 1;
    pub const ANGLED: u32 = 0;
    /// `Import::names` of an include: the whole file.
    pub const WHOLE: &str = "*";
    /// The parameter list that is no parameter: `f(void)`.
    pub const VOID: &str = "void";
    pub const SEPARATOR: &str = "::";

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
}

/// Java's own literals: its manifests, source-root layout, naming of what has no name, and the JDK types whose
/// member types Archify knows (`extract/java/{imports,functions}.mjs`, `graphs/module.mjs` @ 694919b8).
pub mod java {
    pub const MANIFESTS: &[&str] = &["pom.xml", "build.gradle", "build.gradle.kts"];
    /// A conventional source root is `src/<set>/java`.
    pub const SOURCE_ROOT: (&str, &str) = ("src", "java");
    /// Label of the module of a build directory that is the scan root.
    pub const ROOT_LABEL: &str = "(root)";
    pub const STATIC_INITIALIZER: &str = "<static initializer>";
    pub const INSTANCE_INITIALIZER: &str = "<instance initializer>";
    pub const LOCALS: &str = "<locals>";
    pub const VARARGS: &str = "...";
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
}
