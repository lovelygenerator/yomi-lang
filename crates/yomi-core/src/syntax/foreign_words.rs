//! The words of other languages that the diagnostics `unknown_type` and `foreign_syntax` answer with the way to write
//! them in Yomi. To answer one more word, add one line to [`foreign_words`] below (and the word to appendix A of the
//! language spec, which a test compares): the texts, `yomi fix` and the editors follow. No word here is reserved.

/// What a word of another language is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Use {
    /// A type that holds the same values as this one (`i32`): `yomi fix` writes it.
    Type(&'static str),
    /// A number of a width that Yomi does not have (`u8`), whose nearest type is this one. The values are not the same,
    /// so that nothing rewrites it.
    OtherWidth(&'static str),
    /// A set (`HashSet`), which `map<T, ()>` stands for.
    Set,
    /// A map in the order of its keys (`BTreeMap`). A `map` keeps the order of insertion, so that nothing rewrites it.
    SortedMap,
    /// A pointer or a cell around a value (`Box<T>`), which is written as the value itself.
    Holder,
    /// A tuple (`Pair<A, B>`).
    Tuple,
    /// Any value (`Any`) or one of several types (`Union`).
    AnyValue,
    /// A function (`Callable`).
    FnType,
    /// `await h`
    Await,
    /// `var x = 1`
    Declare,
    /// `def f(…)`
    Function,
    /// `not a`
    Not,
    /// An operator between two values (`a and b`), written as this one.
    Operator(&'static str),
    /// The head of a further branch of `if` (`} elif c {`), written as this.
    ElseIf(&'static str),
}

impl Use {
    /// The variant of the text of `unknown_type` or `foreign_syntax`, whose argument `new` is given.
    #[cfg(feature = "messages")]
    pub(crate) fn text_variant(self, new: Option<&str>) -> &'static str {
        match self {
            Use::Type(_) => "type",
            Use::OtherWidth(_) => "width",
            Use::Set => "set",
            Use::SortedMap => "sorted",
            Use::Holder => "holder",
            Use::Tuple => "tuple",
            Use::AnyValue => "any",
            Use::FnType => "fn",
            Use::Await => match new {
                Some("join") => "await_fiber",
                Some("recv") => "await_channel",
                Some("call") => "await_label",
                Some("@") => "await_command",
                Some("") => "await_nothing",
                _ => "await",
            },
            Use::Declare => "declare",
            Use::Function => "function",
            Use::Not => "not",
            Use::Operator(_) | Use::ElseIf(_) => "replace",
        }
    }
}

macro_rules! foreign_words {
    ($($word:literal => $use:expr,)*) => {
        /// The word of the table equal to `word`, and its use.
        pub(crate) fn foreign_word(word: &str) -> Option<(&'static str, Use)> {
            match word {
                $($word => Some(($word, $use)),)*
                _ => None,
            }
        }

        #[cfg(test)]
        const WORDS: &[&str] = &[$($word),*];
    };
}

foreign_words! {
    // Types
    "i32" => Use::Type("int"),
    "isize" => Use::Type("int"),
    "usize" => Use::Type("int"),
    "Int" => Use::Type("int"),
    "Integer" => Use::Type("int"),
    "Float" => Use::Type("float"),
    "Double" => Use::Type("float"),
    "Str" => Use::Type("str"),
    "string" => Use::Type("str"),
    "Bool" => Use::Type("bool"),
    "boolean" => Use::Type("bool"),
    "integer" => Use::Type("int"),
    "Long" => Use::Type("int"),
    "long" => Use::Type("int"),
    "double" => Use::Type("float"),
    "Char" => Use::Type("char"),
    "CharSequence" => Use::Type("str"),
    "List" => Use::Type("list"),
    "Array" => Use::Type("list"),
    "VecDeque" => Use::Type("list"),
    "LinkedList" => Use::Type("list"),
    "MutableList" => Use::Type("list"),
    "ArrayList" => Use::Type("list"),
    "Collection" => Use::Type("list"),
    "Iterable" => Use::Type("list"),
    "Sequence" => Use::Type("list"),
    "IntArray" => Use::Type("list<int>"),
    "LongArray" => Use::Type("list<int>"),
    "FloatArray" => Use::Type("list<float>"),
    "DoubleArray" => Use::Type("list<float>"),
    "BooleanArray" => Use::Type("list<bool>"),
    "Map" => Use::Type("map"),
    "Dict" => Use::Type("map"),
    "dict" => Use::Type("map"),
    "Mapping" => Use::Type("map"),
    "MutableMap" => Use::Type("map"),
    "LinkedHashMap" => Use::Type("map"),
    "Iterator" => Use::Type("Iter"),
    "Optional" => Use::Type("Option"),
    "Unit" => Use::Type("()"),
    "None" => Use::Type("()"),
    "NoneType" => Use::Type("()"),
    "void" => Use::Type("()"),
    "Nothing" => Use::Type("!"),
    "Never" => Use::Type("!"),
    "NoReturn" => Use::Type("!"),
    "i8" => Use::OtherWidth("int"),
    "i16" => Use::OtherWidth("int"),
    "i128" => Use::OtherWidth("int"),
    "u8" => Use::OtherWidth("int"),
    "u16" => Use::OtherWidth("int"),
    "u32" => Use::OtherWidth("int"),
    "u64" => Use::OtherWidth("int"),
    "u128" => Use::OtherWidth("int"),
    "f32" => Use::OtherWidth("float"),
    "Byte" => Use::OtherWidth("int"),
    "Short" => Use::OtherWidth("int"),
    "UByte" => Use::OtherWidth("int"),
    "UShort" => Use::OtherWidth("int"),
    "UInt" => Use::OtherWidth("int"),
    "ULong" => Use::OtherWidth("int"),
    "set" => Use::Set,
    "Set" => Use::Set,
    "HashSet" => Use::Set,
    "BTreeSet" => Use::Set,
    "MutableSet" => Use::Set,
    "LinkedHashSet" => Use::Set,
    "frozenset" => Use::Set,
    "FrozenSet" => Use::Set,
    "BTreeMap" => Use::SortedMap,
    "TreeMap" => Use::SortedMap,
    "Box" => Use::Holder,
    "Rc" => Use::Holder,
    "Arc" => Use::Holder,
    "Cell" => Use::Holder,
    "RefCell" => Use::Holder,
    "Pair" => Use::Tuple,
    "Triple" => Use::Tuple,
    "tuple" => Use::Tuple,
    "Tuple" => Use::Tuple,
    "Any" => Use::AnyValue,
    "any" => Use::AnyValue,
    "object" => Use::AnyValue,
    "Union" => Use::AnyValue,
    "Fn" => Use::FnType,
    "FnMut" => Use::FnType,
    "FnOnce" => Use::FnType,
    "Callable" => Use::FnType,
    "Function" => Use::FnType,
    // Syntax
    "await" => Use::Await,
    "var" => Use::Declare,
    "elif" => Use::ElseIf("else if"),
    "and" => Use::Operator("&&"),
    "or" => Use::Operator("||"),
    "not" => Use::Not,
    "fun" => Use::Function,
    "func" => Use::Function,
    "def" => Use::Function,
    "function" => Use::Function,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    /// The file is missing in a package that has only the crate.
    #[test]
    fn the_spec_lists_every_word() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../spec/language/appendix-omitted.md"
        );
        let Ok(spec) = std::fs::read_to_string(path) else {
            return;
        };
        // The unsigned widths and the others are listed one by one, before the table of what is left out
        let spec = spec.split("| 持たないもの |").next().unwrap_or_default();
        let missing: Vec<_> = WORDS
            .iter()
            .filter(|w| !spec.contains(&format!("`{w}`")))
            .collect();
        assert!(missing.is_empty(), "not in {path}: {missing:?}");
    }

    #[cfg(feature = "messages")]
    #[test]
    fn every_word_has_a_text_that_shows_what_to_write() {
        use crate::messages::{Lang, Messages};
        use crate::{DiagArg, DiagCode};
        for lang in [Lang::En, Lang::Ja] {
            let m = Messages::new(lang);
            for word in WORDS {
                let s = |v: &str| DiagArg::Str(v.to_string());
                let (_, used) = foreign_word(word).unwrap();
                let (code, args, shown) = match used {
                    Use::Type(t) => (
                        DiagCode::UnknownType,
                        vec![("name", s(word)), ("new", s(t))],
                        t,
                    ),
                    Use::OtherWidth(t) => (DiagCode::UnknownType, vec![("name", s(word))], t),
                    Use::Set | Use::SortedMap => {
                        (DiagCode::UnknownType, vec![("name", s(word))], "map<")
                    }
                    Use::Holder => (DiagCode::UnknownType, vec![("name", s(word))], "T"),
                    Use::Tuple => (DiagCode::UnknownType, vec![("name", s(word))], "(A, B)"),
                    Use::AnyValue => (DiagCode::UnknownType, vec![("name", s(word))], "enum"),
                    Use::FnType => (DiagCode::UnknownType, vec![("name", s(word))], "fn("),
                    Use::Operator(new) | Use::ElseIf(new) => (
                        DiagCode::ForeignSyntax,
                        vec![("what", s(word)), ("new", s(new))],
                        new,
                    ),
                    Use::Await => (DiagCode::ForeignSyntax, vec![("what", s(word))], "'join "),
                    Use::Declare => (DiagCode::ForeignSyntax, vec![("what", s(word))], "let mut"),
                    Use::Function => (DiagCode::ForeignSyntax, vec![("what", s(word))], "'fn "),
                    Use::Not => (DiagCode::ForeignSyntax, vec![("what", s(word))], "'!'"),
                };
                let text = m.diagnostic_code(code, &args);
                assert!(
                    text.contains(&format!("'{word}'")) && text.contains(shown),
                    "{lang:?} {word}: {text}"
                );
            }
        }
    }
}
