//! The table of reserved words (section 1.5 of `spec/language/01-lexical.md`). The parser, the registry, the REPL and
//! tools look only at this table.

/// The category of a reserved word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeywordKind {
    /// Words that start declarations (`label`, `fn`, `save`, and so on). Cannot be written inside a label.
    Declaration,
    /// Words that start statements (`jump`, `if`, `return`, and so on).
    Statement,
    /// Words that appear in the middle of syntax (`var`, `in`). Never at the start of a statement.
    Modifier,
    /// Type names.
    Type,
    /// Words that make values (`true`, `false`, `self`).
    Value,
    /// Words kept for future syntax. None now.
    Reserved,
}

/// One reserved word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyword {
    /// The word.
    pub word: &'static str,
    /// The category.
    pub kind: KeywordKind,
    /// Whether it is the first word of syntax that opens a block with `{` at the end of the line.
    pub opens_block: bool,
}

/// Positions where a contextual word has meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextualPosition {
    /// The start of an option in `choice { }`.
    ChoiceOption,
    /// Before the alias of a `use`.
    ImportAlias,
    /// The start of the path of a `use` (the namespace of standard packages).
    ImportNamespace,
    /// After the `.` in the statement `expr.each { name =>`.
    EachStatement,
    /// The start of a line outside labels, followed by a name (a `const` declaration).
    ConstDeclaration,
    /// After the parameters (and return type) of a label (`label f() yields {`).
    LabelYields,
    /// Before `{` where an expression is written (a `map` literal).
    MapLiteral,
    /// The start of a line outside labels, followed by `fn` (an `infix fn` declaration).
    InfixDeclaration,
    /// Before the `{` of a `fn` or `impl` declaration (`fn f<T>(x: T) where T: Ord {`).
    WhereClause,
    /// Before a fiber or a receiver, where a value is waited for (`join h`, `recv rx`).
    PrefixWait,
}

/// A contextual word. Not a reserved word; it has meaning only in certain positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextualKeyword {
    /// The word.
    pub word: &'static str,
    /// The position where it has meaning.
    pub position: ContextualPosition,
}

/// The list of contextual words. In the same order as section 1.5 of the spec.
pub const CONTEXTUAL_KEYWORDS: &[ContextualKeyword] = &[
    ContextualKeyword {
        word: "once",
        position: ContextualPosition::ChoiceOption,
    },
    ContextualKeyword {
        word: "as",
        position: ContextualPosition::ImportAlias,
    },
    ContextualKeyword {
        word: "std",
        position: ContextualPosition::ImportNamespace,
    },
    ContextualKeyword {
        word: "each",
        position: ContextualPosition::EachStatement,
    },
    ContextualKeyword {
        word: "const",
        position: ContextualPosition::ConstDeclaration,
    },
    ContextualKeyword {
        word: "yields",
        position: ContextualPosition::LabelYields,
    },
    ContextualKeyword {
        word: "map",
        position: ContextualPosition::MapLiteral,
    },
    ContextualKeyword {
        word: "infix",
        position: ContextualPosition::InfixDeclaration,
    },
    ContextualKeyword {
        word: "where",
        position: ContextualPosition::WhereClause,
    },
    ContextualKeyword {
        word: "join",
        position: ContextualPosition::PrefixWait,
    },
    ContextualKeyword {
        word: "recv",
        position: ContextualPosition::PrefixWait,
    },
];

/// Whether a word has meaning in some position without being reserved: the contextual words, the built-in constraints and
/// operator traits written after `:` / `impl`, and `type Output`. It cannot be the name of an infix call (`join` and
/// `recv` can: they are read as waits only at the start of an operand).
pub(crate) fn is_contextual(word: &str) -> bool {
    CONTEXTUAL_KEYWORDS
        .iter()
        .any(|c| c.word == word && c.position != ContextualPosition::PrefixWait)
        || matches!(
            word,
            "Eq" | "Ord"
                | "Key"
                | "Lerp"
                | "Display"
                | "Default"
                | "Iterator"
                | "From"
                | "Into"
                | "Serializable"
                | "Output"
                | "PartialEq"
                | "PartialOrd"
                | "Hash"
        )
}

const fn kw(word: &'static str, kind: KeywordKind, opens_block: bool) -> Keyword {
    Keyword {
        word,
        kind,
        opens_block,
    }
}

use KeywordKind::{Declaration, Modifier, Statement, Type, Value};

/// The list of reserved words. In the same order as section 1.5 of the spec.
pub const KEYWORDS: &[Keyword] = &[
    kw("identity", Declaration, false),
    kw("label", Declaration, true),
    kw("jump", Statement, false),
    kw("call", Statement, false),
    kw("choice", Statement, true),
    kw("use", Declaration, false),
    kw("pub", Declaration, false),
    kw("end", Statement, false),
    kw("save", Declaration, false),
    kw("persistent", Declaration, false),
    kw("var", Modifier, false),
    kw("let", Statement, false),
    kw("fn", Declaration, true),
    kw("if", Statement, true),
    kw("else", Statement, true),
    kw("while", Statement, true),
    kw("for", Statement, true),
    kw("loop", Statement, true),
    kw("in", Modifier, false),
    kw("match", Statement, true),
    kw("break", Statement, false),
    kw("continue", Statement, false),
    kw("true", Value, false),
    kw("false", Value, false),
    kw("enum", Declaration, true),
    kw("struct", Declaration, true),
    kw("trait", Declaration, true),
    kw("impl", Declaration, true),
    kw("type", Declaration, false),
    kw("self", Value, false),
    kw("Self", Type, false),
    kw("dyn", Modifier, false),
    kw("mut", Modifier, false),
    kw("return", Statement, false),
    kw("yield", Statement, false),
    kw("spawn", Statement, false),
    kw("defer", Statement, true),
    kw("select", Statement, true),
    kw("scope", Statement, true),
    // Its block is closed by indentation, not by counting braces: `opens_block` is false so that nothing skips it as one
    kw("script", Declaration, false),
];

/// Built-in type names (section 1.5). Not reserved: they can name variables, labels, `fn`s and fields, but no type can be
/// declared with them, and in type positions they always mean the built-in type.
pub const BUILTIN_TYPE_NAMES: &[&str] = &[
    "int",
    "float",
    "i64",
    "f64",
    "fixed",
    "bool",
    "char",
    "str",
    "list",
    "map",
    "Option",
    "Result",
    "Identity",
    "Ordering",
    "Range",
    "Iter",
    "Fiber",
    "JoinError",
    "Sender",
    "Receiver",
    "String",
    "Vec",
    "HashMap",
];

/// Built-in names that make values (section 1.5). Not reserved, but they cannot name variables, labels, `fn`s or variants.
pub const BUILTIN_VALUE_NAMES: &[&str] = &["Some", "None", "Ok", "Err"];

/// Whether it is a built-in type name.
pub fn is_builtin_type_name(word: &str) -> bool {
    BUILTIN_TYPE_NAMES.contains(&word)
}

/// Whether it is a built-in name that makes values.
pub fn is_builtin_value_name(word: &str) -> bool {
    BUILTIN_VALUE_NAMES.contains(&word)
}

/// The entry for the word (`None` if not a reserved word).
pub fn keyword(word: &str) -> Option<&'static Keyword> {
    KEYWORDS.iter().find(|k| k.word == word)
}

/// Whether the character can be part of a name (for completion and extracting names).
pub fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether it is a reserved word.
pub fn is_reserved(word: &str) -> bool {
    keyword(word).is_some()
}

/// Whether it is the first word of syntax that opens a block with `{` at the end of the line.
pub(crate) fn starts_block(word: &str) -> bool {
    keyword(word).is_some_and(|k| k.opens_block)
}

/// Whether it is the first word of a declaration that cannot be written inside a label.
pub(crate) fn is_declaration(word: &str) -> bool {
    keyword(word).is_some_and(|k| k.kind == Declaration)
}

/// Whether it is the first word of a statement that opens a block (`if`, `else`, `while`, `for`, `match`, `choice`).
pub(crate) fn is_block_statement(word: &str) -> bool {
    keyword(word).is_some_and(|k| k.kind == Statement && k.opens_block)
}

/// Whether `path` is where Rust keeps a type that is built in here (`std::collections::HashMap`): it needs no `use`.
#[cfg(any(feature = "dev", feature = "editor", feature = "messages"))]
pub(crate) fn is_std_type_path(path: &str) -> bool {
    matches!(
        path,
        "std::collections::HashMap"
            | "std::vec::Vec"
            | "std::string::String"
            | "std::option::Option"
            | "std::result::Result"
    )
}
