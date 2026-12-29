//! A recognizer made from the EBNF of the spec: whether a source can be read with the rules as written.
//!
//! The rules for tokens (names, literals, stable IDs) are read by hand here, since the spec describes some of them in
//! words; the others follow the EBNF. White space, line ends and comments may come between any two tokens, except that
//! the statements of `{ statement }` end at a line end, a `;` or a `}`, as the spec says in words.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use super::{Block, Piece, pieces};

#[derive(Clone, Debug)]
enum Node {
    Term(String),
    Name(String),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Opt(Box<Node>),
    Repeat(Box<Node>),
    /// A sequence described in words (`? … ?`) of a rule that has no reader here.
    Words(String),
}

/// The rules of a grammar, by name.
pub struct Grammar {
    rules: BTreeMap<String, Node>,
    reserved: BTreeSet<String>,
}

/// The symbols of more than one character. A shorter symbol does not match the start of a longer one.
const SYMBOLS: &[&str] = &[
    "<<=", ">>=", "..=", "=>", "->", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>",
    "==", "!=", "<=", ">=", "&&", "||", "..", "::", "#![", "#[",
];

impl Grammar {
    /// Reads the rules of `blocks`. `reserved` is the text of the section with the reserved words.
    pub fn new<'a>(blocks: impl Iterator<Item = &'a Block>, reserved: &str) -> Self {
        let mut rules = BTreeMap::new();
        for block in blocks {
            let ps: Vec<Piece<'_>> = pieces(&block.text)
                .into_iter()
                .filter(|p| !matches!(p, Piece::Comment(_) | Piece::Other(' ' | '\n' | '\t')))
                .collect();
            let mut at = 0;
            while let Some(Piece::Name(name)) = ps.get(at) {
                // The name and `=`
                at += 2;
                rules.insert(name.to_string(), alternatives(&ps, &mut at));
                at += 1;
            }
        }
        Self {
            rules,
            reserved: reserved.split_whitespace().map(str::to_string).collect(),
        }
    }

    /// The grammar of a script DSL file: a line of a block is a `script_statement`, an option of `choice` a
    /// `script_choice_option`, and a `call` a `script_label_call`. An arm of `select` can also be a `script_select_arm`.
    pub fn script(mut self) -> Self {
        let call = self.rules["script_label_call"].clone();
        self.rules.insert("label_call".to_string(), call);
        let core = self.rules["statement"].clone();
        let mut line = self.rules["script_statement"].clone();
        rename(&mut line, "statement", "core_statement");
        let option = self.rules["script_choice_option"].clone();
        self.rules.insert("core_statement".to_string(), core);
        self.rules.insert("statement".to_string(), line);
        self.rules.insert("choice_option".to_string(), option);
        let arms = ["select_arm", "script_select_arm"].map(|name| self.rules[name].clone());
        self.rules
            .insert("select_arm".to_string(), Node::Alt(arms.to_vec()));
        self
    }

    /// Reads all of `source` as a `module`. The error is the line where the reading stopped, with a mark.
    pub fn read(&self, source: &str) -> Result<(), String> {
        let chars: Vec<char> = without_block_comments(source.trim_start_matches('\u{feff}'))
            .chars()
            .collect();
        let mut r = Reader {
            grammar: self,
            src: &chars,
            memo: HashMap::new(),
            far: 0,
        };
        let ends = r.rule("module", 0);
        if ends.iter().any(|&e| r.skip(e) == chars.len()) {
            return Ok(());
        }
        let far = r.far;
        let start = chars[..far]
            .iter()
            .rposition(|&c| c == '\n')
            .map_or(0, |i| i + 1);
        let end = chars[far..]
            .iter()
            .position(|&c| c == '\n')
            .map_or(chars.len(), |i| far + i);
        let line = chars[..far].iter().filter(|&&c| c == '\n').count() + 1;
        let (before, after): (String, String) = (
            chars[start..far].iter().collect(),
            chars[far..end].iter().collect(),
        );
        Err(format!("line {line}: {before}⟂{after}"))
    }
}

fn rename(node: &mut Node, from: &str, to: &str) {
    match node {
        Node::Name(n) if n == from => *n = to.to_string(),
        Node::Seq(xs) | Node::Alt(xs) => xs.iter_mut().for_each(|x| rename(x, from, to)),
        Node::Opt(x) | Node::Repeat(x) => rename(x, from, to),
        _ => {}
    }
}

fn alternatives(ps: &[Piece<'_>], at: &mut usize) -> Node {
    let mut alts = Vec::new();
    loop {
        alts.push(sequence(ps, at));
        if !matches!(ps[*at], Piece::Other('|')) {
            break;
        }
        *at += 1;
    }
    if alts.len() == 1 {
        alts.remove(0)
    } else {
        Node::Alt(alts)
    }
}

fn sequence(ps: &[Piece<'_>], at: &mut usize) -> Node {
    let mut items = Vec::new();
    loop {
        let node = match &ps[*at] {
            Piece::Other('|' | ';' | ')' | ']' | '}') => break,
            Piece::Other(open @ ('(' | '[' | '{')) => {
                *at += 1;
                let inner = alternatives(ps, at);
                match open {
                    '(' => inner,
                    '[' => Node::Opt(Box::new(inner)),
                    _ => Node::Repeat(Box::new(inner)),
                }
            }
            Piece::Quoted(q) if q.starts_with('?') => Node::Words(q.to_string()),
            Piece::Quoted(q) => Node::Term(q[1..q.len() - 1].replace("\\\\", "\\")),
            Piece::Name(n) => Node::Name(n.to_string()),
            // `…` of a range of characters, only in the rules for tokens
            Piece::Other(c) => Node::Words(c.to_string()),
            Piece::Comment(_) => unreachable!("comments are left out"),
        };
        items.push(node);
        *at += 1;
    }
    if items.len() == 1 {
        items.remove(0)
    } else {
        Node::Seq(items)
    }
}

/// `source` with the text of its block comments made spaces.
fn without_block_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut depth = 0u32;
    let mut in_line_comment = false;
    let mut in_string = false;
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        match (c, next) {
            ('\n', _) => {
                in_line_comment = false;
                out.push('\n');
            }
            ('/', Some('*')) if !in_line_comment && !in_string => {
                chars.next();
                depth += 1;
                out.push_str("  ");
            }
            ('*', Some('/')) if depth > 0 => {
                chars.next();
                depth -= 1;
                out.push_str("  ");
            }
            _ if depth > 0 => out.push(' '),
            ('\\', Some(e)) if in_string => {
                chars.next();
                out.extend([c, e]);
            }
            _ => {
                if c == '"' && !in_line_comment {
                    in_string = !in_string;
                } else if c == '/' && next == Some('/') && !in_string {
                    in_line_comment = true;
                }
                out.push(c);
            }
        }
    }
    out
}

struct Reader<'a> {
    grammar: &'a Grammar,
    src: &'a [char],
    /// The ends a rule can reach from a start.
    memo: HashMap<(&'a str, usize), Rc<[usize]>>,
    /// The furthest place where a token did not match.
    far: usize,
}

fn is_word(c: char) -> bool {
    // The combining marks of the names in the tests (NFC joins them)
    c == '_' || c.is_alphanumeric() || matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

impl<'a> Reader<'a> {
    fn at(&self, i: usize) -> Option<char> {
        self.src.get(i).copied()
    }

    fn starts_with(&self, at: usize, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(i, c)| self.at(at + i) == Some(c))
    }

    /// The end of the run of characters from `at` that `f` accepts.
    fn run(&self, at: usize, f: impl Fn(char) -> bool) -> usize {
        self.src[at.min(self.src.len())..]
            .iter()
            .position(|&c| !f(c))
            .map_or(self.src.len(), |i| at + i)
    }

    /// The start of the next token.
    fn skip(&self, mut at: usize) -> usize {
        loop {
            let next = self.run(at, |c| matches!(c, ' ' | '\t' | '\r' | '\n'));
            let next = if self.starts_with(next, "//") {
                self.run(next, |c| c != '\n')
            } else {
                next
            };
            if next == at {
                return at;
            }
            at = next;
        }
    }

    fn miss(&mut self, at: usize) -> Rc<[usize]> {
        self.far = self.far.max(at);
        Rc::from([])
    }

    fn found(&mut self, start: usize, end: Option<usize>) -> Rc<[usize]> {
        match end {
            Some(end) => Rc::from([end]),
            None => self.miss(start),
        }
    }

    fn term(&mut self, text: &str, at: usize) -> Rc<[usize]> {
        let start = self.skip(at);
        let end = start + text.chars().count();
        let matched = self.starts_with(start, text)
            && if text.ends_with(is_word) {
                !self.at(end).is_some_and(is_word)
            } else {
                // `>` may close two lists of type arguments, and `|` two sides of a lambda without parameters
                matches!(text, ">" | "|" | "&")
                    || !SYMBOLS.iter().any(|s| {
                        s.len() > text.len() && s.starts_with(text) && self.starts_with(start, s)
                    })
            };
        self.found(start, matched.then_some(end))
    }

    fn rule(&mut self, name: &'a str, at: usize) -> Rc<[usize]> {
        if let Some(ends) = self.memo.get(&(name, at)) {
            return ends.clone();
        }
        // Left recursion finds nothing
        self.memo.insert((name, at), Rc::from([]));
        let ends = match self.token(name, at) {
            Some(ends) => ends,
            None => {
                let node = self
                    .grammar
                    .rules
                    .get(name)
                    .unwrap_or_else(|| panic!("no rule {name}"));
                self.node(node, at).into_iter().collect()
            }
        };
        self.memo.insert((name, at), ends.clone());
        ends
    }

    fn node(&mut self, node: &'a Node, at: usize) -> BTreeSet<usize> {
        match node {
            Node::Term(t) => self.term(t, at).iter().copied().collect(),
            Node::Name(n) => self.rule(n, at).iter().copied().collect(),
            Node::Alt(xs) => xs.iter().flat_map(|x| self.node(x, at)).collect(),
            Node::Opt(x) => {
                let mut ends = self.node(x, at);
                ends.insert(at);
                ends
            }
            Node::Seq(xs) => {
                let mut places = BTreeSet::from([at]);
                for x in xs {
                    places = places.into_iter().flat_map(|p| self.node(x, p)).collect();
                }
                places
            }
            Node::Repeat(x) => {
                let statements = matches!(&**x, Node::Name(n) if n == "statement");
                let mut ends = BTreeSet::from([at]);
                let mut todo = vec![at];
                while let Some(p) = todo.pop() {
                    for mut end in self.node(x, p) {
                        if statements {
                            match self.statement_end(end) {
                                Some(e) => end = e,
                                None => continue,
                            }
                        }
                        if end > p && ends.insert(end) {
                            todo.push(end);
                        }
                    }
                }
                ends
            }
            Node::Words(w) => panic!("a rule for tokens has no reader: {w}"),
        }
    }

    /// Where a statement that ends at `at` lets the next one start.
    fn statement_end(&self, at: usize) -> Option<usize> {
        let semi = self.run(at, |c| matches!(c, ' ' | '\t'));
        if self.at(semi) == Some(';') {
            return Some(semi + 1);
        }
        let next = self.skip(at);
        (next == self.src.len()
            || self.at(next) == Some('}')
            || self.src[at..next].contains(&'\n')
            || self.at(at - 1) == Some('}'))
        .then_some(at)
    }

    fn word(&self, at: usize) -> Option<(String, usize)> {
        let first = self.at(at)?;
        if !is_word(first) || first.is_numeric() {
            return None;
        }
        let end = self.run(at, is_word);
        Some((self.src[at..end].iter().collect(), end))
    }

    /// Reads the rule `name` when it is one for tokens.
    fn token(&mut self, name: &str, from: usize) -> Option<Rc<[usize]>> {
        let at = self.skip(from);
        let end = match name {
            "identifier" => {
                let raw = self.starts_with(at, "r#");
                self.word(at + if raw { 2 } else { 0 })
                    .filter(|(w, _)| raw || w != "_" && !self.grammar.reserved.contains(w))
                    .map(|(_, end)| end)
            }
            "reserved_word" => self
                .word(at)
                .filter(|(w, _)| self.grammar.reserved.contains(w))
                .map(|(_, end)| end),
            "number_literal" => self.number(at, true),
            "int_literal" => self.number(at, false),
            // No space comes between `.` and the number
            "tuple_index" => Some(self.run(from, |c| c.is_ascii_digit())).filter(|&e| e > from),
            "string_literal" => return Some(self.string(at, '"', true)),
            "quoted_text" if self.at(at) == Some('「') => {
                return Some(self.string(at, '」', false));
            }
            "quoted_text" => return Some(self.string(at, '"', false)),
            "char_literal" => self.char_literal(at),
            "loop_label" => (self.at(at) == Some('\'') && self.char_literal(at).is_none())
                .then(|| self.word(at + 1).map(|(_, end)| end))
                .flatten(),
            "stable_id" => (self.at(at) == Some('#'))
                .then(|| self.run(at + 1, is_word))
                .filter(|&e| e > at + 1),
            "embed_content" => self.embedded(at),
            "plain_text" => return Some(self.plain_text(at)),
            "sep" => {
                if self.at(at) == Some(';') {
                    Some(at + 1)
                } else {
                    (self.at(at) == Some('}') || self.src[from..at].contains(&'\n')).then_some(at)
                }
            }
            _ => return None,
        };
        Some(self.found(at, end))
    }

    fn number(&self, at: usize, float: bool) -> Option<usize> {
        self.at(at).filter(char::is_ascii_digit)?;
        let radix = ["0x", "0o", "0b"].iter().any(|p| self.starts_with(at, p));
        let digits = |i| self.run(i, |c| c == '_' || c.is_ascii_digit());
        let mut end = if radix {
            self.run(at + 2, |c| c == '_' || c.is_ascii_hexdigit())
        } else {
            digits(at)
        };
        if !float {
            return Some(end);
        }
        let digit_at = |i| self.at(i).is_some_and(|c| c.is_ascii_digit());
        if !radix {
            if self.at(end) == Some('.') && digit_at(end + 1) {
                end = digits(end + 1);
            }
            if matches!(self.at(end), Some('e' | 'E')) {
                let sign = usize::from(matches!(self.at(end + 1), Some('+' | '-')));
                if digit_at(end + 1 + sign) {
                    end = digits(end + 1 + sign);
                }
            }
        }
        Some(self.run(end, is_word))
    }

    fn char_literal(&self, at: usize) -> Option<usize> {
        if self.at(at) != Some('\'') {
            return None;
        }
        let close = if self.at(at + 1) == Some('\\') {
            self.run(at + 3, |c| c != '\'' && c != '\n')
        } else {
            at + 2
        };
        (self.at(close) == Some('\'')).then_some(close + 1)
    }

    /// A string from its opening quote, with the expressions of its `${…}`.
    fn string(&mut self, at: usize, close: char, raw: bool) -> Rc<[usize]> {
        if raw && self.at(at) == Some('r') {
            let quote = self.run(at + 1, |c| c == '#');
            if self.at(quote) == Some('"') {
                let end = format!("\"{}", "#".repeat(quote - at - 1));
                let found = (quote + 1..self.src.len()).find(|&i| self.starts_with(i, &end));
                return self.found(at, found.map(|i| i + end.len()));
            }
        }
        if self.at(at) != Some(if close == '」' { '「' } else { '"' }) {
            return self.miss(at);
        }
        let mut i = at + 1;
        while let Some(c) = self.at(i) {
            if c == close {
                return Rc::from([i + 1]);
            }
            i = if c == '\\' {
                i + 2
            } else if self.starts_with(i, "${") {
                let ends = self.rule("expression", i + 2);
                match ends
                    .iter()
                    .find_map(|&e| self.term("}", e).first().copied())
                {
                    Some(end) => end,
                    None => return self.miss(i),
                }
            } else {
                i + 1
            };
        }
        self.miss(at)
    }

    /// The lines of an embedded block, up to the `}` that closes it.
    fn embedded(&self, at: usize) -> Option<usize> {
        let mut depth = 0;
        (at..self.src.len()).find(|&i| {
            match self.src[i] {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            depth < 0
        })
    }

    /// A line of text: all of it, or up to what may follow it on the line (a stable ID, or the end of a one-line block).
    fn plain_text(&mut self, at: usize) -> Rc<[usize]> {
        let core = self
            .word(at)
            .is_some_and(|(w, _)| self.grammar.reserved.contains(&w));
        let end = self.run(at, |c| c != '\n');
        if core || end == at || matches!(self.at(at), Some('@' | '}')) {
            return self.miss(at);
        }
        (at + 1..end)
            .filter(|&i| matches!(self.src[i], '#' | ';' | '}'))
            .chain([end])
            .collect()
    }
}
