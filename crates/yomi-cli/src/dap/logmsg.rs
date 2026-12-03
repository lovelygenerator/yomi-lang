//! Log messages of breakpoints (logpoints): text with `{name}` placeholders for variables.

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Var(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogMessage {
    parts: Vec<Part>,
}

impl LogMessage {
    /// Parses a message. `\{`, `\}` and `\\` are the characters themselves. `None` for an unclosed or empty `{}`, a stray
    /// `}`, or a `{` inside a placeholder.
    pub fn parse(source: &str) -> Option<LogMessage> {
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut chars = source.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some(n @ ('{' | '}' | '\\')) => text.push(n),
                    Some(n) => {
                        text.push('\\');
                        text.push(n);
                    }
                    None => text.push('\\'),
                },
                '{' => {
                    let mut name = String::new();
                    loop {
                        match chars.next()? {
                            '}' => break,
                            '{' => return None,
                            n => name.push(n),
                        }
                    }
                    let name = name.trim();
                    if name.is_empty() {
                        return None;
                    }
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    parts.push(Part::Var(name.to_string()));
                }
                '}' => return None,
                other => text.push(other),
            }
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        Some(LogMessage { parts })
    }

    /// Builds the message. `value` gives the text of a variable, or `None` when it is not visible (then `missing` is used).
    pub fn render(
        &self,
        value: &dyn Fn(&str) -> Option<String>,
        missing: &dyn Fn(&str) -> String,
    ) -> String {
        self.parts
            .iter()
            .map(|p| match p {
                Part::Text(t) => t.clone(),
                Part::Var(n) => value(n).unwrap_or_else(|| missing(n)),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(source: &str) -> String {
        let m = LogMessage::parse(source).expect("parses");
        m.render(&|n| (n == "x").then(|| "3".to_string()), &|n| {
            format!("<{n}: undefined>")
        })
    }

    #[test]
    fn placeholders_are_replaced_by_values() {
        assert_eq!(render("x is {x}, again {x}"), "x is 3, again 3");
        assert_eq!(render("{ x }"), "3");
        assert_eq!(render("no placeholders"), "no placeholders");
    }

    #[test]
    fn a_missing_variable_is_shown_in_place() {
        assert_eq!(render("a {y} b"), "a <y: undefined> b");
    }

    #[test]
    fn escapes_make_braces_literal() {
        assert_eq!(render(r"\{x\} {x} \\"), r"{x} 3 \");
        assert_eq!(render(r"a\nb"), r"a\nb");
    }

    #[test]
    fn malformed_messages_are_refused() {
        for bad in ["{", "{x", "{}", "{ }", "}", "a } b", "{x{y}}"] {
            assert!(LogMessage::parse(bad).is_none(), "{bad:?}");
        }
    }
}
