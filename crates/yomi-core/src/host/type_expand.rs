//! Expansion of declared type names in type strings.

use crate::prelude::*;

use crate::base::hash::HashMap;

use crate::value::MAX_TYPE_DEPTH;

/// Expands the names of `struct`s and `enum`s in a type string into their declarations, so that two types can be compared
/// by what they contain.
pub(crate) struct Expander<'a> {
    decls: HashMap<&'a str, &'a str>,
}

impl<'a> Expander<'a> {
    /// `types` are the declarations (`name`, shape), as in `TypeDecl::signature`.
    pub(crate) fn new(types: &'a [(String, String)]) -> Self {
        Self {
            decls: types
                .iter()
                .map(|(n, s)| (n.as_str(), s.as_str()))
                .collect(),
        }
    }

    /// The type string with every declared type written as `name shape`.
    /// A type met again while it is being expanded (a recursive type) is written by its name only.
    pub(crate) fn expand(&self, ty: &str) -> String {
        let mut out = String::with_capacity(ty.len());
        self.expand_into(ty, 0, &mut Vec::new(), &mut out);
        out
    }

    fn expand_into<'t>(
        &'t self,
        text: &'t str,
        depth: u32,
        path: &mut Vec<&'t str>,
        out: &mut String,
    ) {
        let mut chars = text.char_indices().peekable();
        while let Some((start, c)) = chars.next() {
            if !(c.is_alphabetic() || c == '_') {
                out.push(c);
                continue;
            }
            let mut end = start + c.len_utf8();
            while let Some(&(i, n)) = chars.peek() {
                if n.is_alphanumeric() || n == '_' {
                    end = i + n.len_utf8();
                    chars.next();
                } else if text[i..].starts_with("::")
                    && text[i + 2..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphabetic() || c == '_')
                {
                    end = i + 2;
                    chars.next();
                    chars.next();
                } else {
                    break;
                }
            }
            let token = &text[start..end];
            match self.decls.get_key_value(token) {
                Some((name, shape)) if depth < MAX_TYPE_DEPTH && !path.contains(name) => {
                    out.push_str(token);
                    // The type arguments come before the shape (`Pair<int, str> struct<A, B> { … }`)
                    if let Some(&(open, '<')) = chars.peek() {
                        let mut level = 0;
                        let mut close = open;
                        for (i, c) in chars.by_ref() {
                            match c {
                                '<' => level += 1,
                                '>' => level -= 1,
                                _ => {}
                            }
                            if level == 0 {
                                close = i;
                                break;
                            }
                        }
                        out.push('<');
                        self.expand_into(&text[open + 1..close], depth + 1, path, out);
                        out.push('>');
                    }
                    out.push(' ');
                    path.push(name);
                    self.expand_into(shape, depth + 1, path, out);
                    path.pop();
                }
                _ => out.push_str(token),
            }
        }
    }
}
