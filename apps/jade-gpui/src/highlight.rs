//! コードブロックの色付け（GPUI に依存しない部分）。
//!
//! Electron 版（CodeMirror の言語と legacy-modes）と同じ 25 言語・同じ別名に対応し、
//! 色の種類も同じ 8 つ（キーワード・文字列・コメント・数・関数・型・プロパティ・タグ）にする。
//! 外部の文法ファイルは使わず、言語ごとの設定（コメント・文字列・キーワード）で動く軽い字句解析で色を決める
//! （CodeMirror の legacy-modes と同じ考え方。数万行のメモでも打つたびに全体を読み直せる速さにする）。
//!
//! Electron 版より足したもの: 関数の呼び出し・`.` の後ろのプロパティ・`$変数` の色、diff の +/- の行の色。

use std::ops::Range;

/// 色の種類（Electron 版の tok-keyword など）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tok {
    Keyword,
    String,
    Comment,
    Number,
    Func,
    Type,
    Prop,
    Tag,
}

/// 文の先頭の語の扱い（Dockerfile の命令・nginx の指示）
#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstWord {
    None,
    /// キーワードの一覧にあればキーワード
    Listed,
    /// 何でもキーワード
    Any,
}

/// C 系などの、設定で決まる言語
struct Spec {
    line_comments: &'static [&'static str],
    block_comments: &'static [(&'static str, &'static str)],
    /// 文字列（開き, 閉じ, 複数行にまたがれるか）
    strings: &'static [(&'static str, &'static str, bool)],
    /// 文字列の中のエスケープの文字（無ければ None。VB・SQL は閉じを 2 つ重ねる）
    escape: Option<u8>,
    keywords: &'static [&'static str],
    types: &'static [&'static str],
    /// true・null など（数の色）
    atoms: &'static [&'static str],
    /// この語の後ろの名前は関数の名前
    func_after: &'static [&'static str],
    /// この語の後ろの名前は型の名前
    type_after: &'static [&'static str],
    case_insensitive: bool,
    /// 大文字で始まる名前は型
    caps_are_types: bool,
    /// `'a'` を 1 文字の文字列として読む（C 系・Rust）
    char_quote: bool,
    /// `#` のコメントは語の頭だけ（シェルの `a#b` はコメントにしない）
    hash_word_start: bool,
    /// 行頭の `#` の行はタグの色（C の #include など）
    hash_meta_line: bool,
    /// `@名前` はタグの色（デコレーター・アノテーション）
    at_meta: bool,
    /// `@名前` はプロパティの色（Ruby のインスタンス変数）
    at_vars: bool,
    /// `$名前` はプロパティの色（シェルの変数）
    dollar_vars: bool,
    /// `:名前` は数の色（Ruby のシンボル）
    symbols: bool,
    /// `"キー":` の文字列はプロパティの色（JSON）
    string_keys: bool,
    /// PowerShell の `-Parameter`・`Verb-Noun`
    powershell: bool,
    /// Rust の `name!` はマクロ（関数の色）
    bang_macros: bool,
    first_word: FirstWord,
}

const BASE: Spec = Spec {
    line_comments: &[],
    block_comments: &[],
    strings: &[("\"", "\"", false), ("'", "'", false)],
    escape: Some(b'\\'),
    keywords: &[],
    types: &[],
    atoms: &["true", "false", "null"],
    func_after: &[],
    type_after: &[],
    case_insensitive: false,
    caps_are_types: false,
    char_quote: false,
    hash_word_start: false,
    hash_meta_line: false,
    at_meta: false,
    at_vars: false,
    dollar_vars: false,
    symbols: false,
    string_keys: false,
    powershell: false,
    bang_macros: false,
    first_word: FirstWord::None,
};

const C_COMMENTS: &[&str] = &["//"];
const C_BLOCK: &[(&str, &str)] = &[("/*", "*/")];
const C_STRINGS: &[(&str, &str, bool)] = &[("\"", "\"", false)];

const JS: Spec = Spec {
    line_comments: C_COMMENTS,
    block_comments: C_BLOCK,
    strings: &[("\"", "\"", false), ("'", "'", false), ("`", "`", true)],
    keywords: &[
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "export",
        "extends",
        "finally",
        "for",
        "function",
        "if",
        "import",
        "in",
        "instanceof",
        "let",
        "new",
        "return",
        "super",
        "switch",
        "this",
        "throw",
        "try",
        "typeof",
        "var",
        "void",
        "while",
        "with",
        "yield",
        "async",
        "await",
        "of",
        "from",
        "as",
        "static",
        "get",
        "set",
        "type",
        "interface",
        "enum",
        "implements",
        "private",
        "public",
        "protected",
        "readonly",
        "declare",
        "namespace",
        "abstract",
        "keyof",
        "satisfies",
    ],
    types: &[
        "string", "number", "boolean", "any", "unknown", "never", "object", "symbol", "bigint",
        "Array", "Promise", "Record", "Map", "Set",
    ],
    atoms: &["true", "false", "null", "undefined", "NaN", "Infinity"],
    func_after: &["function"],
    type_after: &[
        "class",
        "interface",
        "type",
        "enum",
        "extends",
        "implements",
        "new",
    ],
    ..BASE
};

const JSON: Spec = Spec {
    line_comments: C_COMMENTS,
    block_comments: C_BLOCK,
    strings: C_STRINGS,
    string_keys: true,
    ..BASE
};

const PYTHON: Spec = Spec {
    line_comments: &["#"],
    strings: &[
        ("\"\"\"", "\"\"\"", true),
        ("'''", "'''", true),
        ("\"", "\"", false),
        ("'", "'", false),
    ],
    keywords: &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
        "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with",
        "yield", "match", "case", "self",
    ],
    types: &[
        "int", "float", "str", "bool", "list", "dict", "set", "tuple", "bytes", "object",
    ],
    atoms: &["True", "False", "None"],
    func_after: &["def"],
    type_after: &["class"],
    at_meta: true,
    ..BASE
};

const SQL: Spec = Spec {
    line_comments: &["--", "#"],
    block_comments: C_BLOCK,
    strings: &[("'", "'", true), ("`", "`", false)],
    escape: None,
    keywords: &[
        "select",
        "from",
        "where",
        "and",
        "or",
        "not",
        "insert",
        "into",
        "values",
        "update",
        "set",
        "delete",
        "create",
        "table",
        "view",
        "index",
        "drop",
        "alter",
        "add",
        "column",
        "join",
        "inner",
        "left",
        "right",
        "full",
        "outer",
        "cross",
        "on",
        "as",
        "group",
        "by",
        "order",
        "having",
        "limit",
        "offset",
        "union",
        "all",
        "distinct",
        "case",
        "when",
        "then",
        "else",
        "end",
        "is",
        "in",
        "like",
        "between",
        "exists",
        "primary",
        "key",
        "foreign",
        "references",
        "constraint",
        "default",
        "unique",
        "with",
        "returning",
        "asc",
        "desc",
        "begin",
        "commit",
        "rollback",
        "transaction",
        "grant",
        "revoke",
        "truncate",
        "if",
        "replace",
        "procedure",
        "function",
        "trigger",
        "declare",
        "exec",
        "execute",
        "merge",
        "using",
        "over",
        "partition",
        "top",
        "fetch",
        "next",
        "rows",
        "only",
        "cascade",
    ],
    types: &[
        "int",
        "integer",
        "bigint",
        "smallint",
        "tinyint",
        "decimal",
        "numeric",
        "float",
        "real",
        "double",
        "char",
        "varchar",
        "nvarchar",
        "nchar",
        "text",
        "date",
        "time",
        "datetime",
        "datetime2",
        "timestamp",
        "timestamptz",
        "boolean",
        "bool",
        "blob",
        "clob",
        "json",
        "jsonb",
        "uuid",
        "serial",
        "bit",
        "money",
        "interval",
    ],
    atoms: &["true", "false", "null"],
    case_insensitive: true,
    ..BASE
};

const SHELL: Spec = Spec {
    line_comments: &["#"],
    hash_word_start: true,
    dollar_vars: true,
    keywords: &[
        "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
        "in", "function", "return", "exit", "local", "export", "readonly", "declare", "select",
        "time", "break", "continue", "source", "alias", "unset", "shift", "trap", "eval", "exec",
        "set",
    ],
    atoms: &["true", "false"],
    ..BASE
};

const POWERSHELL: Spec = Spec {
    line_comments: &["#"],
    block_comments: &[("<#", "#>")],
    strings: &[
        ("@\"", "\"@", true),
        ("@'", "'@", true),
        ("\"", "\"", true),
        ("'", "'", true),
    ],
    escape: Some(b'`'),
    hash_word_start: true,
    dollar_vars: true,
    powershell: true,
    case_insensitive: true,
    keywords: &[
        "begin",
        "break",
        "catch",
        "class",
        "continue",
        "data",
        "define",
        "do",
        "dynamicparam",
        "else",
        "elseif",
        "end",
        "enum",
        "exit",
        "filter",
        "finally",
        "for",
        "foreach",
        "from",
        "function",
        "if",
        "in",
        "param",
        "process",
        "return",
        "switch",
        "throw",
        "trap",
        "try",
        "until",
        "using",
        "var",
        "while",
        "workflow",
    ],
    atoms: &["$true", "$false", "$null"],
    func_after: &["function", "filter"],
    type_after: &["class", "enum"],
    ..BASE
};

const CLIKE_ATOMS: &[&str] = &["true", "false", "null", "nullptr", "NULL"];

const JAVA: Spec = Spec {
    line_comments: C_COMMENTS,
    block_comments: C_BLOCK,
    strings: &[("\"\"\"", "\"\"\"", true), ("\"", "\"", false)],
    char_quote: true,
    at_meta: true,
    caps_are_types: true,
    keywords: &[
        "abstract",
        "assert",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "do",
        "else",
        "enum",
        "extends",
        "final",
        "finally",
        "for",
        "goto",
        "if",
        "implements",
        "import",
        "instanceof",
        "interface",
        "native",
        "new",
        "package",
        "private",
        "protected",
        "public",
        "return",
        "static",
        "strictfp",
        "super",
        "switch",
        "synchronized",
        "this",
        "throw",
        "throws",
        "transient",
        "try",
        "volatile",
        "while",
        "var",
        "record",
        "yield",
    ],
    types: &[
        "boolean", "byte", "char", "double", "float", "int", "long", "short", "void",
    ],
    atoms: CLIKE_ATOMS,
    type_after: &[
        "class",
        "interface",
        "enum",
        "extends",
        "implements",
        "new",
        "record",
    ],
    ..BASE
};

const CSHARP: Spec = Spec {
    strings: &[
        ("@\"", "\"", true),
        ("$\"", "\"", false),
        ("\"\"\"", "\"\"\"", true),
        ("\"", "\"", false),
    ],
    hash_meta_line: true,
    at_meta: false,
    keywords: &[
        "abstract",
        "as",
        "base",
        "break",
        "case",
        "catch",
        "checked",
        "class",
        "const",
        "continue",
        "default",
        "delegate",
        "do",
        "else",
        "enum",
        "event",
        "explicit",
        "extern",
        "finally",
        "fixed",
        "for",
        "foreach",
        "goto",
        "if",
        "implicit",
        "in",
        "interface",
        "internal",
        "is",
        "lock",
        "namespace",
        "new",
        "operator",
        "out",
        "override",
        "params",
        "private",
        "protected",
        "public",
        "readonly",
        "ref",
        "return",
        "sealed",
        "sizeof",
        "stackalloc",
        "static",
        "struct",
        "switch",
        "this",
        "throw",
        "try",
        "typeof",
        "unchecked",
        "unsafe",
        "using",
        "virtual",
        "volatile",
        "while",
        "async",
        "await",
        "var",
        "get",
        "set",
        "init",
        "record",
        "where",
        "yield",
        "select",
        "from",
    ],
    types: &[
        "bool", "byte", "char", "decimal", "double", "float", "int", "long", "object", "sbyte",
        "short", "string", "uint", "ulong", "ushort", "void", "dynamic",
    ],
    type_after: &["class", "interface", "enum", "struct", "new", "record"],
    ..JAVA
};

const KOTLIN: Spec = Spec {
    keywords: &[
        "as",
        "break",
        "class",
        "continue",
        "do",
        "else",
        "for",
        "fun",
        "if",
        "in",
        "interface",
        "is",
        "object",
        "package",
        "return",
        "super",
        "this",
        "throw",
        "try",
        "typealias",
        "val",
        "var",
        "when",
        "while",
        "by",
        "catch",
        "constructor",
        "companion",
        "data",
        "enum",
        "final",
        "finally",
        "get",
        "import",
        "init",
        "inline",
        "internal",
        "lateinit",
        "open",
        "override",
        "private",
        "protected",
        "public",
        "sealed",
        "set",
        "suspend",
        "abstract",
    ],
    types: &[
        "Int", "Long", "Short", "Byte", "Double", "Float", "Boolean", "Char", "String", "Unit",
        "Any", "Nothing",
    ],
    func_after: &["fun"],
    type_after: &["class", "interface", "object", "typealias"],
    ..JAVA
};

const C_KEYWORDS: &[&str] = &[
    "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for",
    "goto", "if", "inline", "register", "restrict", "return", "sizeof", "static", "struct",
    "switch", "typedef", "union", "volatile", "while",
];
const C_TYPES: &[&str] = &[
    "char", "double", "float", "int", "long", "short", "signed", "unsigned", "void", "bool",
    "size_t", "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t", "uint32_t",
    "uint64_t",
];

const C: Spec = Spec {
    line_comments: C_COMMENTS,
    block_comments: C_BLOCK,
    strings: C_STRINGS,
    char_quote: true,
    hash_meta_line: true,
    keywords: C_KEYWORDS,
    types: C_TYPES,
    atoms: CLIKE_ATOMS,
    type_after: &["struct", "union", "enum"],
    ..BASE
};

const CPP: Spec = Spec {
    keywords: &[
        "auto",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "constexpr",
        "continue",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "explicit",
        "export",
        "extern",
        "for",
        "friend",
        "goto",
        "if",
        "inline",
        "mutable",
        "namespace",
        "new",
        "noexcept",
        "operator",
        "private",
        "protected",
        "public",
        "register",
        "return",
        "sizeof",
        "static",
        "static_cast",
        "dynamic_cast",
        "reinterpret_cast",
        "const_cast",
        "struct",
        "switch",
        "template",
        "this",
        "throw",
        "try",
        "typedef",
        "typename",
        "union",
        "using",
        "virtual",
        "volatile",
        "while",
        "override",
        "final",
    ],
    types: &[
        "char", "double", "float", "int", "long", "short", "signed", "unsigned", "void", "bool",
        "size_t", "string", "vector", "map", "wchar_t",
    ],
    type_after: &["class", "struct", "union", "enum", "typename"],
    ..C
};

const GO: Spec = Spec {
    line_comments: C_COMMENTS,
    block_comments: C_BLOCK,
    strings: &[("\"", "\"", false), ("`", "`", true)],
    char_quote: true,
    keywords: &[
        "break",
        "case",
        "chan",
        "const",
        "continue",
        "default",
        "defer",
        "else",
        "fallthrough",
        "for",
        "func",
        "go",
        "goto",
        "if",
        "import",
        "interface",
        "map",
        "package",
        "range",
        "return",
        "select",
        "struct",
        "switch",
        "type",
        "var",
    ],
    types: &[
        "bool",
        "byte",
        "complex64",
        "complex128",
        "error",
        "float32",
        "float64",
        "int",
        "int8",
        "int16",
        "int32",
        "int64",
        "rune",
        "string",
        "uint",
        "uint8",
        "uint16",
        "uint32",
        "uint64",
        "uintptr",
        "any",
    ],
    atoms: &["true", "false", "nil", "iota"],
    func_after: &["func"],
    type_after: &["type"],
    ..BASE
};

const RUST: Spec = Spec {
    line_comments: C_COMMENTS,
    block_comments: C_BLOCK,
    strings: &[("r#\"", "\"#", true), ("\"", "\"", true)],
    char_quote: true,
    caps_are_types: true,
    bang_macros: true,
    hash_meta_line: false,
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
        "pub", "ref", "return", "self", "static", "struct", "super", "trait", "type", "unsafe",
        "use", "where", "while",
    ],
    types: &[
        "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "str", "u8",
        "u16", "u32", "u64", "u128", "usize", "Self",
    ],
    atoms: &["true", "false", "None", "Some", "Ok", "Err"],
    func_after: &["fn"],
    type_after: &["struct", "enum", "trait", "type", "impl"],
    ..BASE
};

const RUBY: Spec = Spec {
    line_comments: &["#"],
    block_comments: &[("=begin", "=end")],
    at_vars: true,
    symbols: true,
    caps_are_types: true,
    keywords: &[
        "alias",
        "and",
        "begin",
        "break",
        "case",
        "class",
        "def",
        "defined?",
        "do",
        "else",
        "elsif",
        "end",
        "ensure",
        "for",
        "if",
        "in",
        "module",
        "next",
        "not",
        "or",
        "redo",
        "rescue",
        "retry",
        "return",
        "self",
        "super",
        "then",
        "undef",
        "unless",
        "until",
        "when",
        "while",
        "yield",
        "require",
        "include",
        "attr_accessor",
        "attr_reader",
        "private",
        "puts",
    ],
    atoms: &["true", "false", "nil"],
    func_after: &["def"],
    type_after: &["class", "module"],
    ..BASE
};

const VB: Spec = Spec {
    line_comments: &["'", "rem "],
    strings: &[("\"", "\"", false)],
    escape: None,
    case_insensitive: true,
    keywords: &[
        "addhandler",
        "andalso",
        "as",
        "byref",
        "byval",
        "call",
        "case",
        "catch",
        "class",
        "const",
        "dim",
        "do",
        "each",
        "else",
        "elseif",
        "end",
        "enum",
        "event",
        "exit",
        "for",
        "friend",
        "function",
        "get",
        "handles",
        "if",
        "implements",
        "imports",
        "in",
        "inherits",
        "interface",
        "is",
        "loop",
        "me",
        "module",
        "mybase",
        "namespace",
        "new",
        "next",
        "not",
        "of",
        "on",
        "option",
        "or",
        "orelse",
        "overrides",
        "private",
        "property",
        "protected",
        "public",
        "raiseevent",
        "redim",
        "return",
        "select",
        "set",
        "shared",
        "static",
        "step",
        "structure",
        "sub",
        "then",
        "throw",
        "to",
        "try",
        "until",
        "using",
        "wend",
        "while",
        "with",
        "and",
        "xor",
        "mod",
    ],
    types: &[
        "boolean", "byte", "char", "date", "decimal", "double", "integer", "long", "object",
        "short", "single", "string", "variant",
    ],
    atoms: &["true", "false", "nothing"],
    func_after: &["function", "sub"],
    type_after: &["class", "module", "structure", "interface", "new"],
    ..BASE
};

const DOCKERFILE: Spec = Spec {
    line_comments: &["#"],
    hash_word_start: true,
    dollar_vars: true,
    case_insensitive: true,
    first_word: FirstWord::Listed,
    keywords: &[
        "from",
        "run",
        "cmd",
        "label",
        "maintainer",
        "expose",
        "env",
        "add",
        "copy",
        "entrypoint",
        "volume",
        "user",
        "workdir",
        "arg",
        "onbuild",
        "stopsignal",
        "healthcheck",
        "shell",
        "as",
    ],
    ..BASE
};

const NGINX: Spec = Spec {
    line_comments: &["#"],
    hash_word_start: true,
    dollar_vars: true,
    first_word: FirstWord::Any,
    atoms: &["on", "off"],
    ..BASE
};

/// 言語の読み方
enum Kind {
    Spec(&'static Spec),
    Yaml,
    Ini,
    Toml,
    Markup,
    Css,
    Diff,
}

/// 言語（``` の後ろに書く名前と別名。Electron 版の codeLanguages と同じ）
const LANGS: &[(&[&str], Kind)] = &[
    (&["js", "javascript", "node", "jsx"], Kind::Spec(&JS)),
    (&["ts", "typescript", "tsx"], Kind::Spec(&JS)),
    (&["json", "jsonc"], Kind::Spec(&JSON)),
    (&["py", "python"], Kind::Spec(&PYTHON)),
    (&["sql"], Kind::Spec(&SQL)),
    (&["html", "htm"], Kind::Markup),
    (&["css"], Kind::Css),
    (&["xml", "svg"], Kind::Markup),
    (&["yaml", "yml"], Kind::Yaml),
    (
        &["sh", "bash", "shell", "zsh", "console"],
        Kind::Spec(&SHELL),
    ),
    (&["ps1", "powershell", "pwsh"], Kind::Spec(&POWERSHELL)),
    (&["java"], Kind::Spec(&JAVA)),
    (&["cs", "csharp", "c#"], Kind::Spec(&CSHARP)),
    (&["kt", "kotlin"], Kind::Spec(&KOTLIN)),
    (&["c", "h"], Kind::Spec(&C)),
    (&["cpp", "c++", "cc", "hpp"], Kind::Spec(&CPP)),
    (&["go", "golang"], Kind::Spec(&GO)),
    (&["rs", "rust"], Kind::Spec(&RUST)),
    (&["rb", "ruby"], Kind::Spec(&RUBY)),
    (&["vb", "vba", "vbnet", "vbs"], Kind::Spec(&VB)),
    (&["dockerfile", "docker"], Kind::Spec(&DOCKERFILE)),
    (&["ini", "properties", "conf", "cfg", "env"], Kind::Ini),
    (&["toml"], Kind::Toml),
    (&["nginx"], Kind::Spec(&NGINX)),
    (&["diff", "patch"], Kind::Diff),
];

/// ``` の後ろに書いた言語名から、言語を選ぶ（大文字・小文字は区別しない。知らない言語は None）
fn kind_of(lang: &str) -> Option<&'static Kind> {
    let name = lang.split_whitespace().next()?.to_lowercase();
    LANGS
        .iter()
        .find(|(names, _)| names.contains(&name.as_str()))
        .map(|(_, k)| k)
}

/// 色を付けられる言語か
#[cfg(test)]
fn supports(lang: &str) -> bool {
    kind_of(lang).is_some()
}

/// コードブロックの中身に色を付ける。戻り値は中身の中の位置（重ならない・前から順）
pub fn highlight(lang: &str, code: &str) -> Vec<(Range<usize>, Tok)> {
    let Some(kind) = kind_of(lang) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    match kind {
        Kind::Spec(spec) => Scanner::new(spec, code, &mut out).run(),
        Kind::Yaml => yaml(code, &mut out),
        Kind::Ini => ini(code, &mut out),
        Kind::Toml => toml(code, &mut out),
        Kind::Markup => markup(code, &mut out),
        Kind::Css => css(code, &mut out),
        Kind::Diff => diff(code, &mut out),
    }
    out
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn starts_with_ci(s: &str, pat: &str) -> bool {
    s.len() >= pat.len() && s.as_bytes()[..pat.len()].eq_ignore_ascii_case(pat.as_bytes())
}

/// 数（16 進・小数・単位の付いたものも 1 つにする）の終わり
fn number_end(s: &str, at: usize) -> usize {
    let mut end = at;
    for (i, c) in s[at..].char_indices() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            end = at + i + c.len_utf8();
        } else {
            break;
        }
    }
    // 末尾の . は数に含めない（`1.` の後ろのメソッドなど）
    if s[at..end].ends_with('.') {
        end - 1
    } else {
        end
    }
}

fn ident_end(s: &str, at: usize) -> usize {
    s[at..]
        .char_indices()
        .find(|(_, c)| !is_ident(*c))
        .map_or(s.len(), |(i, _)| at + i)
}

/// 設定で決まる言語の字句解析
struct Scanner<'a> {
    spec: &'static Spec,
    s: &'a str,
    out: &'a mut Vec<(Range<usize>, Tok)>,
    pos: usize,
    /// 直前の語（関数名・型名の判定に使う。小文字にしたもの）
    prev_word: String,
    /// 文の先頭か（Dockerfile・nginx）
    stmt_start: bool,
}

impl<'a> Scanner<'a> {
    fn new(spec: &'static Spec, s: &'a str, out: &'a mut Vec<(Range<usize>, Tok)>) -> Self {
        Self {
            spec,
            s,
            out,
            pos: 0,
            prev_word: String::new(),
            stmt_start: true,
        }
    }

    fn push(&mut self, r: Range<usize>, t: Tok) {
        if !r.is_empty() {
            self.out.push((r, t));
        }
    }

    fn rest(&self) -> &str {
        &self.s[self.pos..]
    }

    fn at_line_start(&self) -> bool {
        self.s[..self.pos]
            .rsplit('\n')
            .next()
            .is_some_and(|l| l.trim().is_empty())
    }

    fn prev_char(&self) -> Option<char> {
        self.s[..self.pos].chars().next_back()
    }

    fn line_end(&self) -> usize {
        self.rest()
            .find('\n')
            .map_or(self.s.len(), |i| self.pos + i)
    }

    fn run(mut self) {
        let spec = self.spec;
        while self.pos < self.s.len() {
            let c = self.rest().chars().next().expect("位置は文字の境目");
            if c == '\n' {
                if spec.first_word == FirstWord::Listed {
                    self.stmt_start = true;
                }
                self.pos += 1;
                continue;
            }
            if c.is_whitespace() {
                self.pos += c.len_utf8();
                continue;
            }
            if self.comment() || self.string() {
                continue;
            }
            let start = self.pos;
            if spec.hash_meta_line && c == '#' && self.at_line_start() {
                let end = self.line_end();
                self.push(start..end, Tok::Tag);
                self.pos = end;
                continue;
            }
            if (c == '@' && (spec.at_meta || spec.at_vars))
                || (c == '$' && spec.dollar_vars)
                || (c == ':' && spec.symbols)
            {
                let next = self.rest()[1..].chars().next();
                // `$var`・`${var}`・`@decorator`・`:sym`。`::` や `$ ` は記号のまま
                if c == '$' && next == Some('{') {
                    let end = self
                        .rest()
                        .find('}')
                        .map_or(self.line_end(), |i| start + i + 1);
                    self.push(start..end, Tok::Prop);
                    self.pos = end;
                    continue;
                }
                if next.is_some_and(is_ident_start) && !(c == ':' && self.prev_char() == Some(':'))
                {
                    let end = ident_end(self.s, start + 1);
                    let word = &self.s[start..end];
                    let tok = match c {
                        '@' if spec.at_meta => Tok::Tag,
                        ':' => Tok::Number,
                        _ if spec.atoms.iter().any(|a| a.eq_ignore_ascii_case(word)) => Tok::Number,
                        _ => Tok::Prop,
                    };
                    self.push(start..end, tok);
                    self.pos = end;
                    continue;
                }
            }
            if spec.powershell && c == '-' && self.prev_char().is_none_or(|p| !is_ident(p)) {
                let next = self.rest()[1..].chars().next();
                if next.is_some_and(char::is_alphabetic) {
                    let end = ident_end(self.s, start + 1);
                    let word = self.s[start + 1..end].to_lowercase();
                    const OPS: &[&str] = &[
                        "eq",
                        "ne",
                        "gt",
                        "ge",
                        "lt",
                        "le",
                        "like",
                        "notlike",
                        "match",
                        "notmatch",
                        "contains",
                        "notcontains",
                        "in",
                        "notin",
                        "replace",
                        "and",
                        "or",
                        "not",
                        "xor",
                        "is",
                        "isnot",
                        "as",
                        "split",
                        "join",
                        "f",
                    ];
                    let tok = if OPS.contains(&word.as_str()) {
                        Tok::Keyword
                    } else {
                        Tok::Prop
                    };
                    self.push(start..end, tok);
                    self.pos = end;
                    continue;
                }
            }
            if c.is_ascii_digit() && self.prev_char().is_none_or(|p| !is_ident(p)) {
                let end = number_end(self.s, start);
                self.push(start..end, Tok::Number);
                self.pos = end;
                self.prev_word.clear();
                continue;
            }
            if is_ident_start(c) {
                self.word();
                continue;
            }
            if matches!(c, ';' | '{' | '}') && spec.first_word == FirstWord::Any {
                self.stmt_start = true;
            }
            self.pos += c.len_utf8();
        }
    }

    /// コメントなら読み進めて true
    fn comment(&mut self) -> bool {
        let spec = self.spec;
        let start = self.pos;
        for (open, close) in spec.block_comments {
            // Ruby の =begin は行頭だけ
            if self.rest().starts_with(open) && (!open.starts_with('=') || self.at_line_start()) {
                let end = self.rest()[open.len()..]
                    .find(close)
                    .map_or(self.s.len(), |i| start + open.len() + i + close.len());
                self.push(start..end, Tok::Comment);
                self.pos = end;
                return true;
            }
        }
        for lc in spec.line_comments {
            let hit = if spec.case_insensitive {
                starts_with_ci(self.rest(), lc)
            } else {
                self.rest().starts_with(lc)
            };
            if !hit {
                continue;
            }
            // REM などの語のコメントは語の頭だけ。# は設定により語の頭だけ
            let word_like = lc.starts_with(|c: char| c.is_alphabetic());
            if (word_like || (spec.hash_word_start && *lc == "#"))
                && self
                    .prev_char()
                    .is_some_and(|p| !p.is_whitespace() && p != ';')
            {
                continue;
            }
            let end = self.line_end();
            self.push(start..end, Tok::Comment);
            self.pos = end;
            return true;
        }
        false
    }

    /// 文字列なら読み進めて true
    fn string(&mut self) -> bool {
        let spec = self.spec;
        let start = self.pos;
        if spec.char_quote && self.rest().starts_with('\'') {
            // 'a'・'\n' のような 1 文字だけ（Rust の 'a ライフタイムは文字列にしない）
            let body = &self.rest()[1..];
            let len = if let Some(escaped) = body.strip_prefix('\\') {
                // 中身は \ と、閉じの ' の手前まで
                escaped.find('\'').map(|i| i + 1)
            } else {
                body.chars()
                    .next()
                    .filter(|c| *c != '\'' && *c != '\n')
                    .and_then(|c| {
                        body[c.len_utf8()..]
                            .starts_with('\'')
                            .then_some(c.len_utf8())
                    })
            };
            if let Some(len) = len.filter(|l| *l <= 10) {
                let end = start + 1 + len + 1;
                self.push(start..end, Tok::String);
                self.pos = end;
                return true;
            }
            self.pos += 1;
            return true;
        }
        for (open, close, multi) in spec.strings {
            if !self.rest().starts_with(open) {
                continue;
            }
            // バイトで比べる（区切りの記号はすべて ASCII なので、日本語の途中で一致することはない）
            let bytes = self.s.as_bytes();
            let close_b = close.as_bytes();
            let mut i = start + open.len();
            let end = loop {
                if i >= bytes.len() {
                    break bytes.len();
                }
                if bytes[i] == b'\n' && !multi {
                    break i;
                }
                if Some(bytes[i]) == spec.escape {
                    i += 2;
                    continue;
                }
                if bytes[i..].starts_with(close_b) {
                    // VB・SQL は閉じを 2 つ重ねると、閉じでなく文字
                    if spec.escape.is_none() && bytes[i + close_b.len()..].starts_with(close_b) {
                        i += close_b.len() * 2;
                        continue;
                    }
                    break i + close_b.len();
                }
                i += 1;
            }
            .min(bytes.len());
            // 位置を文字の境目にそろえる
            let end = (end..=self.s.len())
                .find(|e| self.s.is_char_boundary(*e))
                .unwrap_or(self.s.len());
            let tok = if spec.string_keys
                && self.s[end..]
                    .trim_start_matches([' ', '\t'])
                    .starts_with(':')
            {
                Tok::Prop
            } else {
                Tok::String
            };
            self.push(start..end, tok);
            self.pos = end;
            return true;
        }
        false
    }

    /// 名前を読んで、種類を決める
    fn word(&mut self) {
        let spec = self.spec;
        let start = self.pos;
        let mut end = ident_end(self.s, start);
        // PowerShell の Verb-Noun（Get-ChildItem）は 1 つの名前
        if spec.powershell {
            while self.s[end..].starts_with('-')
                && self.s[end + 1..].starts_with(char::is_alphabetic)
            {
                end = ident_end(self.s, end + 1);
            }
        }
        let word = &self.s[start..end];
        let lower = word.to_lowercase();
        let key = if spec.case_insensitive {
            lower.as_str()
        } else {
            word
        };
        let is_kw = spec.keywords.contains(&key);
        let after = self.s[end..].trim_start_matches([' ', '\t']);
        let prev = std::mem::take(&mut self.prev_word);
        let tok = if spec.first_word != FirstWord::None && self.stmt_start {
            self.stmt_start = false;
            match spec.first_word {
                FirstWord::Any => Some(Tok::Keyword),
                _ if is_kw => Some(Tok::Keyword),
                _ => None,
            }
        } else if spec.first_word != FirstWord::None {
            spec.atoms.contains(&key).then_some(Tok::Number)
        } else if is_kw {
            Some(Tok::Keyword)
        } else if spec.atoms.contains(&key) {
            Some(Tok::Number)
        } else if spec.types.contains(&key) {
            Some(Tok::Type)
        } else if spec.func_after.iter().any(|w| prev == *w) {
            Some(Tok::Func)
        } else if spec.type_after.iter().any(|w| prev == *w) {
            Some(Tok::Type)
        } else if after.starts_with('(')
            // Rust のマクロ（println!）・PowerShell のコマンド（Get-ChildItem）
            || (spec.bang_macros && after.starts_with('!') && !after.starts_with("!="))
            || (spec.powershell && word.contains('-'))
        {
            Some(Tok::Func)
        } else if self.prev_char() == Some('.') && self.s[..start].len() >= 2 {
            Some(Tok::Prop)
        } else if spec.caps_are_types && word.starts_with(|c: char| c.is_ascii_uppercase()) {
            Some(Tok::Type)
        } else {
            None
        };
        if let Some(t) = tok {
            self.push(start..end, t);
        }
        self.prev_word = lower;
        self.pos = end;
    }
}

// ---------- 行ごとに読む言語 ----------

/// 行の並び（行の先頭の位置, 行の文字）
fn lines(s: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut pos = 0;
    s.split('\n').map(move |l| {
        let at = pos;
        pos += l.len() + 1;
        (at, l)
    })
}

/// 行の中の `#` からのコメント（語の頭のものだけ）。戻り値はコメントの始まり（行の中の位置）
fn hash_comment(line: &str, marks: &[char]) -> Option<usize> {
    let mut quote = None;
    let mut prev = ' ';
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if marks.contains(&c) && prev.is_whitespace() => return Some(i),
            None => {}
        }
        prev = c;
    }
    None
}

/// 値（文字列・数・真偽）に色を付ける
fn scalar(line_start: usize, value: &str, offset: usize, out: &mut Vec<(Range<usize>, Tok)>) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return;
    }
    let at = line_start + offset + (value.len() - value.trim_start().len());
    let r = at..at + trimmed.len();
    let lower = trimmed.to_lowercase();
    if trimmed.starts_with(['"', '\'']) {
        out.push((r, Tok::String));
    } else if matches!(
        lower.as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
    ) || trimmed.parse::<f64>().is_ok()
        || trimmed.starts_with(|c: char| c.is_ascii_digit()) && trimmed.contains(['-', ':'])
    {
        out.push((r, Tok::Number));
    }
}

fn yaml(code: &str, out: &mut Vec<(Range<usize>, Tok)>) {
    for (at, line) in lines(code) {
        let (body, comment) = match hash_comment(line, &['#']) {
            Some(i) => (&line[..i], Some(i)),
            None => (line, None),
        };
        if body.trim_start() == "---" || body.trim_start() == "..." {
            out.push((at..at + body.trim_end().len(), Tok::Tag));
        } else {
            // 行頭の「- 」を飛ばし、キー: 値 に分ける
            let indent = body.len() - body.trim_start_matches([' ', '-']).len();
            let rest = &body[indent..];
            let key_end = rest
                .find(": ")
                .or_else(|| rest.trim_end().strip_suffix(':').map(|k| k.len()));
            match key_end {
                Some(k)
                    if !rest.starts_with(['"', '\'', '{', '['])
                        || rest[..k].ends_with(['"', '\'']) =>
                {
                    out.push((at + indent..at + indent + k, Tok::Prop));
                    let value = &rest[k + 1..];
                    yaml_value(at + indent + k + 1, value, out);
                }
                _ => yaml_value(at + indent, rest, out),
            }
        }
        if let Some(i) = comment {
            out.push((at + i..at + line.len(), Tok::Comment));
        }
    }
}

fn yaml_value(at: usize, value: &str, out: &mut Vec<(Range<usize>, Tok)>) {
    let t = value.trim_start();
    let lead = value.len() - t.len();
    // アンカー・参照・型の指定（&a *a !!str）
    if t.starts_with(['&', '*', '!']) {
        let end = t.find(' ').unwrap_or(t.len());
        out.push((at + lead..at + lead + end, Tok::Tag));
        return yaml_value(at + lead + end, &t[end..], out);
    }
    if !t.starts_with(['|', '>']) {
        scalar(at, value, 0, out);
    }
}

fn ini(code: &str, out: &mut Vec<(Range<usize>, Tok)>) {
    for (at, line) in lines(code) {
        let t = line.trim_start();
        let lead = line.len() - t.len();
        if t.starts_with(['#', ';', '!']) {
            out.push((at + lead..at + line.len(), Tok::Comment));
        } else if t.starts_with('[') {
            out.push((at + lead..at + line.trim_end().len(), Tok::Tag));
        } else if let Some(eq) = t.find(['=', ':']) {
            out.push((at + lead..at + lead + t[..eq].trim_end().len(), Tok::Prop));
            let value = t[eq + 1..].trim();
            if !value.is_empty() {
                let v = at + lead + eq + 1 + (t[eq + 1..].len() - t[eq + 1..].trim_start().len());
                out.push((v..v + value.len(), Tok::String));
            }
        }
    }
}

fn toml(code: &str, out: &mut Vec<(Range<usize>, Tok)>) {
    let mut in_multi: Option<&str> = None;
    for (at, line) in lines(code) {
        if let Some(close) = in_multi {
            match line.find(close) {
                Some(i) => {
                    out.push((at..at + i + 3, Tok::String));
                    in_multi = None;
                }
                None => out.push((at..at + line.len(), Tok::String)),
            }
            continue;
        }
        let (body, comment) = match hash_comment(line, &['#']) {
            Some(i) => (&line[..i], Some(i)),
            None => (line, None),
        };
        let t = body.trim_start();
        let lead = body.len() - t.len();
        if t.starts_with('[') {
            out.push((at + lead..at + body.trim_end().len(), Tok::Tag));
        } else if let Some(eq) = t.find('=') {
            out.push((at + lead..at + lead + t[..eq].trim_end().len(), Tok::Prop));
            let value = &t[eq + 1..];
            let v_at = at + lead + eq + 1;
            let vt = value.trim_start();
            let open = ["\"\"\"", "'''"].into_iter().find(|q| vt.starts_with(q));
            match open {
                Some(q) if !vt[3..].contains(q) => {
                    let s = v_at + (value.len() - vt.len());
                    out.push((s..at + body.trim_end().len(), Tok::String));
                    in_multi = Some(q);
                }
                _ => scalar(v_at, value, 0, out),
            }
        }
        if let Some(i) = comment {
            out.push((at + i..at + line.len(), Tok::Comment));
        }
    }
}

fn markup(code: &str, out: &mut Vec<(Range<usize>, Tok)>) {
    let mut pos = 0;
    while let Some(i) = code[pos..].find('<') {
        let start = pos + i;
        let rest = &code[start..];
        let (open, close, tok) = if rest.starts_with("<!--") {
            ("<!--", "-->", Tok::Comment)
        } else if rest.starts_with("<![CDATA[") {
            ("<![CDATA[", "]]>", Tok::String)
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            ("<", ">", Tok::Tag)
        } else {
            ("", "", Tok::Tag)
        };
        if !open.is_empty() {
            let end = rest[open.len()..]
                .find(close)
                .map_or(code.len(), |j| start + open.len() + j + close.len());
            out.push((start..end, tok));
            pos = end;
            continue;
        }
        // タグ: <名前 属性="値" ...>
        let name_start = start + 1 + usize::from(rest[1..].starts_with('/'));
        let name_end = code[name_start..]
            .find(|c: char| !(is_ident(c) || matches!(c, '-' | ':' | '.')))
            .map_or(code.len(), |j| name_start + j);
        if name_end == name_start {
            pos = start + 1;
            continue;
        }
        out.push((name_start..name_end, Tok::Tag));
        let mut p = name_end;
        while p < code.len() {
            let c = code[p..].chars().next().expect("境目");
            if c == '>' {
                p += 1;
                break;
            }
            if c == '"' || c == '\'' {
                let end = code[p + 1..].find(c).map_or(code.len(), |j| p + 1 + j + 1);
                out.push((p..end, Tok::String));
                p = end;
            } else if is_ident_start(c) {
                let end = code[p..]
                    .find(|c: char| !(is_ident(c) || matches!(c, '-' | ':' | '.')))
                    .map_or(code.len(), |j| p + j);
                out.push((p..end, Tok::Prop));
                p = end;
            } else {
                p += c.len_utf8();
            }
        }
        pos = p;
    }
}

fn css(code: &str, out: &mut Vec<(Range<usize>, Tok)>) {
    let mut depth = 0usize;
    let mut p = 0;
    while p < code.len() {
        let rest = &code[p..];
        let c = rest.chars().next().expect("境目");
        if let Some(body) = rest.strip_prefix("/*") {
            let end = body.find("*/").map_or(code.len(), |j| p + 2 + j + 2);
            out.push((p..end, Tok::Comment));
            p = end;
            continue;
        }
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            '"' | '\'' => {
                let end = rest[1..].find(c).map_or(code.len(), |j| p + 1 + j + 1);
                out.push((p..end, Tok::String));
                p = end;
                continue;
            }
            '@' => {
                let end = ident_end_css(code, p + 1);
                out.push((p..end, Tok::Keyword));
                p = end;
                continue;
            }
            '#' if depth > 0 => {
                let end = ident_end_css(code, p + 1);
                out.push((p..end, Tok::Number));
                p = end;
                continue;
            }
            '.' | '#' if depth == 0 => {
                let end = ident_end_css(code, p + 1);
                out.push((p..end, Tok::Type));
                p = end;
                continue;
            }
            '!' if rest.starts_with("!important") => {
                out.push((p..p + 10, Tok::Keyword));
                p += 10;
                continue;
            }
            _ if c.is_ascii_digit()
                || (c == '-' && rest[1..].starts_with(|d: char| d.is_ascii_digit())) =>
            {
                let end = number_end(code, p + usize::from(c == '-')).max(p + 1);
                let end = end
                    + code[end..]
                        .find(|c: char| c != '%')
                        .unwrap_or(code.len() - end);
                out.push((p..end, Tok::Number));
                p = end;
                continue;
            }
            _ if is_ident_start(c)
                || (c == '-' && rest[1..].starts_with(|d: char| is_ident_start(d) || d == '-')) =>
            {
                let end = ident_end_css(code, p);
                let after = code[end..].trim_start_matches([' ', '\t']);
                if depth == 0 {
                    out.push((p..end, Tok::Tag));
                } else if after.starts_with(':') && !after.starts_with("::") {
                    out.push((p..end, Tok::Prop));
                } else if after.starts_with('(') {
                    out.push((p..end, Tok::Func));
                }
                p = end;
                continue;
            }
            _ => {}
        }
        p += c.len_utf8();
    }
}

fn ident_end_css(s: &str, at: usize) -> usize {
    s[at..]
        .find(|c: char| !(is_ident(c) || c == '-'))
        .map_or(s.len(), |j| at + j)
}

fn diff(code: &str, out: &mut Vec<(Range<usize>, Tok)>) {
    for (at, line) in lines(code) {
        let tok = match line.chars().next() {
            Some('+') => Tok::String,
            Some('-') => Tok::Tag,
            Some('@') => Tok::Func,
            _ if line.starts_with("diff ") || line.starts_with("index ") => Tok::Keyword,
            _ => continue,
        };
        out.push((at..at + line.len(), tok));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 色を付けた所の文字と種類
    fn toks(lang: &str, code: &str) -> Vec<(String, Tok)> {
        highlight(lang, code)
            .into_iter()
            .map(|(r, t)| (code[r].to_owned(), t))
            .collect()
    }

    fn has(lang: &str, code: &str, text: &str, tok: Tok) -> bool {
        toks(lang, code).contains(&(text.to_owned(), tok))
    }

    #[test]
    fn aliases_and_unknown() {
        assert!(supports("TS"));
        assert!(supports("ps1"));
        assert!(supports("c#"));
        assert!(!supports("mermaid"));
        assert!(highlight("mermaid", "graph").is_empty());
    }

    #[test]
    fn javascript() {
        let code = "const sum = (xs) => xs.reduce((a, b) => a + b, 0); // 合計\nlet s = `a\nb`;";
        assert!(has("js", code, "const", Tok::Keyword));
        assert!(has("js", code, "reduce", Tok::Func));
        assert!(has("js", code, "0", Tok::Number));
        assert!(has("js", code, "// 合計", Tok::Comment));
        assert!(has("js", code, "`a\nb`", Tok::String)); // 複数行のテンプレート文字列
    }

    #[test]
    fn json_keys() {
        let code = r#"{"name": "jade", "n": 1.5, "ok": true}"#;
        assert!(has("json", code, "\"name\"", Tok::Prop));
        assert!(has("json", code, "\"jade\"", Tok::String));
        assert!(has("json", code, "1.5", Tok::Number));
        assert!(has("json", code, "true", Tok::Number));
    }

    #[test]
    fn sql_is_case_insensitive() {
        let code = "SELECT id FROM users WHERE name = 'a''b' -- x";
        assert!(has("sql", code, "SELECT", Tok::Keyword));
        assert!(has("sql", code, "'a''b'", Tok::String));
        assert!(has("sql", code, "-- x", Tok::Comment));
    }

    #[test]
    fn python() {
        let code = "@dec\ndef f(x):\n    \"\"\"doc\n    \"\"\"\n    return None  # c";
        assert!(has("py", code, "@dec", Tok::Tag));
        assert!(has("py", code, "f", Tok::Func));
        assert!(has("py", code, "\"\"\"doc\n    \"\"\"", Tok::String));
        assert!(has("py", code, "None", Tok::Number));
        assert!(has("py", code, "# c", Tok::Comment));
    }

    #[test]
    fn shell_and_powershell() {
        let sh = "echo $HOME a#b # c";
        assert!(has("bash", sh, "$HOME", Tok::Prop));
        assert!(has("bash", sh, "# c", Tok::Comment));
        assert!(!toks("bash", sh).iter().any(|(t, _)| t.contains("#b")));
        let ps = "Get-ChildItem -Recurse | Where-Object { $_.Length -gt 1 } <# c #>";
        assert!(has("ps1", ps, "Get-ChildItem", Tok::Func));
        assert!(has("ps1", ps, "-Recurse", Tok::Prop));
        assert!(has("ps1", ps, "-gt", Tok::Keyword));
        assert!(has("ps1", ps, "<# c #>", Tok::Comment));
    }

    #[test]
    fn clike_and_rust() {
        let c = "#include <stdio.h>\nint main() { char c = 'x'; }";
        assert!(has("c", c, "#include <stdio.h>", Tok::Tag));
        assert!(has("c", c, "int", Tok::Type));
        assert!(has("c", c, "'x'", Tok::String));
        let rs = "fn f<'a>(s: &'a str) -> Vec<u8> { println!(\"{s}\"); }";
        assert!(has("rs", rs, "f", Tok::Func));
        assert!(has("rs", rs, "Vec", Tok::Type));
        assert!(has("rs", rs, "println", Tok::Func));
        assert!(!toks("rs", rs).iter().any(|(t, _)| t.starts_with("'a")));
    }

    #[test]
    fn vb_comments_and_strings() {
        let code = "Dim s As String = \"a\"\"b\" ' c\nREM d";
        assert!(has("vb", code, "Dim", Tok::Keyword));
        assert!(has("vb", code, "\"a\"\"b\"", Tok::String));
        assert!(has("vb", code, "' c", Tok::Comment));
        assert!(has("vb", code, "REM d", Tok::Comment));
    }

    #[test]
    fn dockerfile_and_nginx() {
        let d = "FROM node:20 AS build\nRUN npm ci # c";
        assert!(has("dockerfile", d, "FROM", Tok::Keyword));
        assert!(has("dockerfile", d, "RUN", Tok::Keyword));
        assert!(!has("dockerfile", d, "npm", Tok::Keyword));
        let n = "server { listen 80; root $root; }";
        assert!(has("nginx", n, "server", Tok::Keyword));
        assert!(has("nginx", n, "listen", Tok::Keyword));
        assert!(has("nginx", n, "$root", Tok::Prop));
    }

    #[test]
    fn line_languages() {
        let y = "name: jade # c\nlist:\n  - 1\n  - \"s\"";
        assert!(has("yaml", y, "name", Tok::Prop));
        assert!(has("yaml", y, "# c", Tok::Comment));
        assert!(has("yaml", y, "1", Tok::Number));
        assert!(has("yaml", y, "\"s\"", Tok::String));
        let i = "[db]\nhost=localhost\n; c";
        assert!(has("ini", i, "[db]", Tok::Tag));
        assert!(has("ini", i, "host", Tok::Prop));
        assert!(has("ini", i, "localhost", Tok::String));
        assert!(has("ini", i, "; c", Tok::Comment));
        let t = "[a]\nb = \"\"\"x\ny\"\"\"\nc = 1 # d";
        assert!(has("toml", t, "\"\"\"x", Tok::String));
        assert!(has("toml", t, "y\"\"\"", Tok::String));
        assert!(has("toml", t, "1", Tok::Number));
    }

    #[test]
    fn markup_and_css() {
        let h = "<!-- c --><a href=\"x\">t</a>";
        assert!(has("html", h, "<!-- c -->", Tok::Comment));
        assert!(has("html", h, "a", Tok::Tag));
        assert!(has("html", h, "href", Tok::Prop));
        assert!(has("html", h, "\"x\"", Tok::String));
        let c = ".btn:hover { color: #fff; margin: 0 4px !important; } /* c */";
        assert!(has("css", c, ".btn", Tok::Type));
        assert!(has("css", c, "color", Tok::Prop));
        assert!(has("css", c, "#fff", Tok::Number));
        assert!(has("css", c, "4px", Tok::Number));
        assert!(has("css", c, "!important", Tok::Keyword));
        assert!(has("css", c, "/* c */", Tok::Comment));
    }

    #[test]
    fn diff_lines() {
        let d = "@@ -1 +1 @@\n-old\n+new\n same";
        assert!(has("diff", d, "-old", Tok::Tag));
        assert!(has("diff", d, "+new", Tok::String));
        assert!(has("diff", d, "@@ -1 +1 @@", Tok::Func));
    }

    #[test]
    fn tokens_are_ordered_and_on_char_boundaries() {
        for (names, _) in LANGS {
            let code = "日本語 \"文字列\" 'あ' # コメント // コメント\n値: 1";
            let t = highlight(names[0], code);
            for w in t.windows(2) {
                assert!(w[0].0.end <= w[1].0.start, "{}: {:?}", names[0], t);
            }
            for (r, _) in &t {
                assert!(code.is_char_boundary(r.start) && code.is_char_boundary(r.end));
            }
        }
    }
}
