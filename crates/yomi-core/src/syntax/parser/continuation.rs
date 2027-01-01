//! Statements whose expressions continue over several physical lines (an open bracket at the end of a line).

use super::*;
use crate::syntax::ast::{Src, SrcLines};

/// The most continuation lines after the first line, where the lines can be text (a script DSL file, the REPL) and a
/// `where` clause. In a core language file, a declaration ends them instead ([`starts_declaration`]).
const MAX_CONTINUATION_LINES: usize = 256;

/// The physical lines of one statement, joined into one line.
pub(crate) struct Joined {
    pub text: String,
    pub segs: Vec<Seg>,
    /// The comments of the physical lines (dropped from `text`), in order.
    #[cfg_attr(
        not(feature = "fmt"),
        allow(dead_code, reason = "used only by the formatter")
    )]
    pub comments: Vec<Cmt>,
    /// The blocks read line by line, by the position of their mark in `text`.
    pub blocks: Vec<(usize, VBlock)>,
}

/// A comment inside a statement over several lines.
#[cfg_attr(
    not(feature = "fmt"),
    allow(dead_code, reason = "used only by the formatter")
)]
#[derive(Clone)]
pub(crate) struct Cmt {
    pub line: u32,
    pub text: String,
    /// The line has nothing but the comment.
    pub only: bool,
}

/// Whether the first line of a block statement: its `{` at the outermost level opens the block, not a literal.
pub(crate) fn is_block_header(t: &str) -> bool {
    let word = first_word(t);
    word == "else"
        || starts_block(word)
        || is_let_else_header(t)
        || is_label_call_header(t)
        || is_labeled_loop_header(t)
}

/// Whether the line opens a loop with a label (`'outer: for …`, `'outer: while …`, `'outer: loop {`).
fn is_labeled_loop_header(t: &str) -> bool {
    labeled_loop_word(t).is_some()
}

/// The word of the loop that a line with a label opens (`for` of `'outer: for …`).
fn labeled_loop_word(t: &str) -> Option<&str> {
    let rest = t.strip_prefix('\'')?;
    let name = rest.len()
        - rest
            .trim_start_matches(|c: char| c == '_' || c.is_alphanumeric())
            .len();
    let word = first_word(
        rest[name..]
            .strip_prefix(':')?
            .trim_start_matches([' ', '\t']),
    );
    (name > 0 && matches!(word, "while" | "for" | "loop")).then_some(word)
}

/// Whether the line is a label call that opens its block: `call f() {`, `call f() { a =>`, `let x = call f() {`,
/// `x = call f() {`.
pub(crate) fn is_label_call_header(t: &str) -> bool {
    let head = strip_comment(t).trim_end();
    let opens = head.ends_with('{') || head.strip_suffix("=>").and_then(|h| h.rfind('{')).is_some();
    if !opens {
        return false;
    }
    let word = first_word(t);
    if matches!(word, "call" | "spawn") {
        return true;
    }
    // `one two = call f() {` is a line of text
    if word != "let" && (word.is_empty() || !writes_to_place(&t[word.len()..])) {
        return false;
    }
    ["call", "spawn"].iter().any(|kw| {
        let mut rest = head;
        while let Some(i) = rest.find(kw) {
            let before = rest[..i].trim_end();
            let after = &rest[i + kw.len()..];
            // `=call f() {` has nothing before the `=`, so it is a line of text
            if before.len() > 1
                && before.ends_with('=')
                && !before.ends_with("==")
                && after.starts_with([' ', '\t'])
            {
                return true;
            }
            rest = after;
        }
        false
    })
}

/// Whether the line is `let pattern = expr else {` (the `{` at the end opens the `else` block).
pub(crate) fn is_let_else_header(t: &str) -> bool {
    if first_word(t) != "let" {
        return false;
    }
    let Some(head) = strip_comment(t).trim_end().strip_suffix('{') else {
        return false;
    };
    head.trim_end().strip_suffix("else").is_some_and(|r| {
        !r.chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
            && !continues_if_expr(r)
    })
}

/// Whether the line is `let pattern = expr else { … }` with the `else` block closed on the line (a one-line `let … else`).
pub(crate) fn is_inline_let_else(t: &str) -> bool {
    if first_word(t) != "let" {
        return false;
    }
    let code = strip_comment(t).trim_end();
    let code = code.strip_suffix(';').map_or(code, str::trim_end);
    let Some(close) = code.len().checked_sub(1).filter(|_| code.ends_with('}')) else {
        return false;
    };
    let mut open = Vec::new();
    count(code, 0, close, false, true, &mut open);
    let Some(&(_, at)) = open.last() else {
        return false;
    };
    code[..at].trim_end().strip_suffix("else").is_some_and(|r| {
        // A branch read line by line (`if c ⟨block⟩ else { 0 }` in a joined line) continues an `if` expression
        !r.chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
            && !r.trim_end().ends_with(crate::syntax::expr::BLOCK_MARK)
            && !continues_if_expr(r)
    })
}

/// Whether an `else` after `before` continues an `if` expression: `before` ends with the `}` of a branch of an `if`
/// expression that is not its last `else` (`let w = if c { 1 } else {` is not `let … else`).
fn continues_if_expr(before: &str) -> bool {
    let t = before.trim_end();
    let Some(close) = t.len().checked_sub(1).filter(|_| t.ends_with('}')) else {
        return false;
    };
    let mut open = Vec::new();
    count(t, 0, close, false, true, &mut open);
    match open.last() {
        Some(&('b', at)) => {
            let head = t[..at].trim_end();
            !head.strip_suffix("else").is_some_and(|r| {
                !r.chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
        }
        _ => false,
    }
}

/// Whether a line is classified as a statement line (②③ of 2.1), so that its brackets are counted.
pub(crate) fn is_statement_line(t: &str) -> bool {
    if t.starts_with('@') {
        return true;
    }
    let word = first_word(t);
    if word.is_empty() {
        // (`'outer: loop {` can also be an expression)
        return matches!(labeled_loop_word(t), Some("for" | "while"));
    }
    // `self::name「…」` may be a quote line, so `self` is read like a name here
    if is_reserved(word) && word != "self" {
        return true;
    }
    let after = &t[word.len()..];
    if assign_op_at(after).is_some() {
        return true;
    }
    writes_to_place(after)
}

/// Whether `rest`, right after the first name of a line, goes on as a place (`::name`, `.name`, `.0`, `[index]`) that is
/// assigned to or whose updating method is called. `parse_target_stmt` reads the same form; a line that it does not read is text, and
/// text must not be joined with the next lines.
fn writes_to_place(rest: &str) -> bool {
    place_use(rest).is_some()
}

/// What a line does with the place it starts with ([`writes_to_place`]).
#[derive(PartialEq)]
enum PlaceUse {
    Assign,
    Method,
}

fn place_use(mut rest: &str) -> Option<PlaceUse> {
    loop {
        if let Some(r) = rest.strip_prefix("::") {
            let word = first_word(r);
            if word.is_empty() {
                return None;
            }
            rest = &r[word.len()..];
        } else if let Some(r) = rest.strip_prefix('.') {
            let word = first_word(r);
            if word.is_empty() {
                let digits = r.trim_start_matches(|c: char| c.is_ascii_digit());
                if digits.len() == r.len() {
                    return None;
                }
                rest = digits;
                continue;
            }
            rest = &r[word.len()..];
            if rest.starts_with('(') {
                return STATEMENT_METHODS
                    .contains(&word)
                    .then_some(PlaceUse::Method);
            }
        } else if rest.starts_with('[') {
            let close = closing_bracket(rest)?;
            rest = &rest[close + 1..];
        } else {
            return assign_op_at(rest).map(|_| PlaceUse::Assign);
        }
    }
}

/// Where the `[` at the start of `s` is closed.
fn closing_bracket(s: &str) -> Option<usize> {
    s.match_indices(']').map(|(i, _)| i).find(|&i| {
        let mut open = Vec::new();
        count(s, 0, i + 1, false, true, &mut open);
        open.is_empty()
    })
}

/// Whether a line starts like a call without `@`: a name or path (`name`, `module::name`, `self`, `Self::name`) followed by `(`, `.`
/// or `[`, or by `{` (a call with only a block argument, `( )` omitted). In a core language file such a line is a call
/// statement (2.1).
pub(crate) fn is_bare_call_line(t: &str) -> bool {
    if super::foreign::is_wait_line(t) {
        return true;
    }
    let mut rest = t;
    let mut head = true;
    loop {
        let word = first_word(rest);
        // A segment after `::` may be a reserved word (`body::jump`)
        // `Self::name(…)` calls an associated function of the type being implemented (`Self { … }` is a value)
        let self_path = word == "Self" && rest[word.len()..].starts_with("::");
        if word.is_empty() || (head && is_reserved(word) && word != "self" && !self_path) {
            return false;
        }
        head = false;
        rest = skip_type_args(&rest[word.len()..]);
        match rest.strip_prefix("::") {
            Some(r) => rest = r,
            None => break,
        }
    }
    rest.starts_with(['(', '['])
        || rest
            .trim_start_matches([' ', '\t'])
            .starts_with(['{', BLOCK_MARK])
        || rest
            .strip_prefix('.')
            .is_some_and(|r| !first_word(r).is_empty())
}

/// `t` after `::<…>` at its start (type arguments), or `t` itself.
fn skip_type_args(t: &str) -> &str {
    let Some(r) = t.strip_prefix("::<") else {
        return t;
    };
    let mut depth = 1;
    for (i, c) in r.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return &r[i + 1..];
                }
            }
            _ => {}
        }
    }
    t
}

/// Counts the brackets of `text[from..to]` into `open` (the unclosed ones, with byte positions). Strings (including the
/// `${ }` in them) and comments are skipped. With `header`, a `{` while nothing is open (and the `{` of `.each {`) opens a
/// block and is not counted; with `all`, every bracket is counted.
///
/// A `{` that opens a value block (after `if`, `if let … =`, `else` or `=>`) is kept as `b`, the `{` of a `match`
/// expression as `m`, and other ones as `{`.
/// Counts the brackets left open in `text[from..to]`. A string literal still open at `to` is put on `open` as `"` (`R` for
/// a raw one), at its opening `"`, and is read on from there by the next call. Returns where a `//` comment starts, if
/// one does.
fn count_brackets(
    text: &str,
    from: usize,
    to: usize,
    header: bool,
    open: &mut Vec<(char, usize)>,
) -> Option<usize> {
    count(text, from, to, header, false, open)
}

/// Where the raw string literal whose `"` is at `at` ends (after its closing `"` and `#`s), if it ends in `text`.
fn raw_string_close(text: &str, at: usize) -> Option<usize> {
    let hashes = text.as_bytes()[..at]
        .iter()
        .rev()
        .take_while(|&&c| c == b'#')
        .count();
    let close = format!("\"{}", "#".repeat(hashes));
    text[at + 1..]
        .find(&close)
        .map(|e| at + 1 + e + close.len())
}

/// Whether a string literal is open at the end of the text counted into `open` (it goes on to the next line).
pub(crate) fn string_open(open: &[(char, usize)]) -> bool {
    matches!(open.last(), Some(('"' | 'R', _)))
}

/// The pending `if`/`else` (`b`), `match` (`m`) and `loop` (`l`) whose `{` is still to come, the outermost first (`if (if a
/// { 1 } else { 2 }) == 1 {`, also without the `( )`): the depth, the kind, and whether the `=` of `if let` is still to come.
type Pending = Vec<(usize, char, bool)>;

/// Adds the pending word `p`. Those that are deeper cannot get a `{` any more.
fn set_pending(pend: &mut Pending, p: (usize, char, bool)) {
    pend.retain(|&(d, ..)| d <= p.0);
    pend.push(p);
}

/// The kind of the `{` at `depth` that a pending word waits for (which then waits no more).
fn take_pending(pend: &mut Pending, depth: usize) -> Option<char> {
    pend.retain(|&(d, ..)| d <= depth);
    pend.pop_if(|&mut (d, _, equals)| d == depth && !equals)
        .map(|(_, k, _)| k)
}

fn count(
    text: &str,
    from: usize,
    to: usize,
    header: bool,
    all: bool,
    open: &mut Vec<(char, usize)>,
) -> Option<usize> {
    count_from(text, (from, to), (header, all), open, &mut Vec::new())
}

fn count_from(
    text: &str,
    (from, to): (usize, usize),
    (header, all): (bool, bool),
    open: &mut Vec<(char, usize)>,
    pend: &mut Pending,
) -> Option<usize> {
    let mut in_str = false;
    let mut esc = false;
    // Where the string literal being read starts (its `"`)
    let mut str_at = 0;
    let b = text.as_bytes();
    let mut i = from;
    // A string literal that an earlier line left open
    match open.last().copied() {
        Some(('"', at)) => {
            open.pop();
            in_str = true;
            str_at = at;
        }
        // (The `"` is in `text` when it holds the lines joined so far; a line counted alone looks for a bare `"`)
        Some(('R', at)) => match if at < from && text.as_bytes().get(at) == Some(&b'"') {
            raw_string_close(text, at)
        } else {
            text[from..].find('"').map(|e| from + e + 1)
        } {
            Some(end) if end <= to => {
                open.pop();
                i = end.max(from);
            }
            _ => return None,
        },
        _ => {}
    }
    // The depth of a `=>` right before (only whitespace after it so far)
    let mut arrow: Option<usize> = None;
    // The block of an `if` or a `match` closed right before (only whitespace after it so far): its depth and kind
    let mut closed: Option<(usize, char)> = None;
    while i < to {
        let c = b[i];
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            } else if c == b'$' && b.get(i + 1) == Some(&b'{') {
                // `$` marks a `{` of `${`, so that its `}` goes back into the string also on a later line
                open.push(('$', i + 1));
                in_str = false;
                i += 1;
            }
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 {
            // `#` before a word makes a raw identifier (`r#match`), never a keyword
            let prev_word = i > 0
                && (b[i - 1].is_ascii_alphanumeric()
                    || b[i - 1] == b'_'
                    || b[i - 1] == b'#'
                    || b[i - 1] >= 0x80);
            let mut end = i;
            while end < to && (b[end].is_ascii_alphanumeric() || b[end] == b'_' || b[end] >= 0x80) {
                end += 1;
            }
            if !prev_word {
                let depth = open.len();
                match &text[i..end] {
                    // `else if` waits for one `{`
                    "if" if text[..i].trim_end().ends_with("else")
                        && pend.last() == Some(&(depth, 'b', false)) => {}
                    "if" | "else" => set_pending(pend, (depth, 'b', false)),
                    "match" => set_pending(pend, (depth, 'm', false)),
                    // A `loop` expression (`x.loop` is a name)
                    "loop" if !text[..i].trim_end().ends_with('.') => {
                        set_pending(pend, (depth, 'l', false))
                    }
                    "let" => {
                        if let Some((d, 'b', equals)) = pend.last_mut()
                            && *d == depth
                        {
                            *equals = true;
                        }
                    }
                    _ => {}
                }
            }
            arrow = None;
            closed = None;
            i = end;
            continue;
        }
        let before = if matches!(c, b' ' | b'\t') {
            None
        } else {
            closed.take()
        };
        match c {
            b' ' | b'\t' => {}
            b'\'' if let Some(end) = super::char_literal_end(text, i).filter(|&e| e <= to) => {
                arrow = None;
                i = end;
                continue;
            }
            b'"' => {
                arrow = None;
                if super::raw_string_end(text, i).is_some() {
                    match raw_string_close(text, i) {
                        Some(end) if end <= to => {
                            i = end;
                            continue;
                        }
                        _ => {
                            open.push(('R', i));
                            return None;
                        }
                    }
                }
                in_str = true;
                str_at = i;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => return Some(i),
            b'=' if b.get(i + 1) == Some(&b'>') => {
                pend.retain(|&(d, ..)| d < open.len());
                arrow = Some(open.len());
                i += 2;
                continue;
            }
            b'=' => {
                let compare = matches!(b.get(i + 1), Some(b'='))
                    || (i > 0 && matches!(b[i - 1], b'=' | b'!' | b'<' | b'>'));
                if !compare
                    && let Some((d, _, equals)) = pend.last_mut()
                    && *d == open.len()
                {
                    *equals = false;
                }
                arrow = None;
            }
            b'(' | b'[' => {
                open.push((c as char, i));
                arrow = None;
            }
            b'{' => {
                let depth = open.len();
                let after_call = text[..i].trim_end().ends_with(')');
                let kind = if arrow == Some(depth) {
                    'b'
                } else {
                    match take_pending(pend, depth) {
                        Some(k) => k,
                        // The block before was a block argument in the head (`if xs.any() { … } {`)
                        None if let Some((_, k)) = before.filter(|&(d, _)| d == depth) => k,
                        // The body of a lambda (`|x| {`), read as the items of a block argument
                        _ if after_call
                            || text[..i].trim_end().ends_with('|')
                            || after_lambda_return_type(&text[..i]) =>
                        {
                            'k'
                        }
                        // A block expression (`let a = {`, `return {`) is read like the body of a lambda
                        _ if opens_block_expr(&text[..i]) => 'k',
                        // A labeled block (`'a: {`) is read like the body of a `loop` expression
                        _ if after_block_label(&text[..i]) => 'q',
                        _ if after_name(&text[..i]) => 's',
                        _ => '{',
                    }
                };
                arrow = None;
                let each = text[..i].trim_end().ends_with(".each");
                if all || !(open.is_empty() && (header || each)) {
                    open.push((kind, i));
                }
            }
            b')' | b']' | b'}' => {
                arrow = None;
                let want = match c {
                    b')' => '(',
                    b']' => '[',
                    _ => '{',
                };
                if open.last().is_some_and(|(o, _)| {
                    *o == want
                        || (want == '{' && matches!(o, 'b' | 'm' | 'k' | 'l' | 'q' | 's' | '$'))
                }) && let Some((o, _)) = open.pop()
                {
                    match o {
                        '$' => in_str = true,
                        'b' | 'm' => closed = Some((open.len(), o)),
                        _ => {}
                    }
                }
            }
            _ => arrow = None,
        }
        i += 1;
    }
    if in_str {
        open.push(('"', str_at));
    }
    None
}

/// Whether `before` ends with the parameters and return type of a lambda (`|x| -> Option<int>`), so a `{` after it opens
/// the lambda's body.
fn after_lambda_return_type(before: &str) -> bool {
    // Read from the end, so that a long joined line is not searched again for each of its `{`s
    let head = before.trim_end().trim_end_matches(|c| {
        is_ident_continue(c)
            || matches!(
                c,
                ' ' | '\t' | '<' | '>' | ',' | '(' | ')' | '[' | ']' | ':' | '&'
            )
    });
    before[head.len()..].starts_with('>')
        && head
            .strip_suffix('-')
            .is_some_and(|h| h.trim_end().ends_with('|'))
}

/// Whether a `{` after `before` starts a block expression: it follows `=` (not a comparison), `return` or `break`.
fn opens_block_expr(before: &str) -> bool {
    let t = before.trim_end();
    if let Some(r) = t.strip_suffix('=') {
        return !r.ends_with(['=', '!', '<', '>']);
    }
    let word = t
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_ident_continue(c))
        .last()
        .map_or("", |(i, _)| &t[i..]);
    matches!(word, "return" | "break") && !t[..t.len() - word.len()].ends_with(['.', '#', ':'])
}

/// Whether `before` ends with the label of a labeled block (`'a:`).
fn after_block_label(before: &str) -> bool {
    let Some(t) = before.trim_end().strip_suffix(':') else {
        return false;
    };
    let name_at = t
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_ident_continue(c))
        .last()
        .map(|(i, _)| i);
    name_at.is_some_and(|i| t[..i].ends_with('\'') && !t[..i - 1].ends_with(['\'', '"']))
}

/// Whether `before` (the text before a `{`) ends with a name that may be a callee written without `( )` or the type of a
/// struct literal (`f {`, `m::f {`, `x.f {`, `T {`): not a reserved word, `map` or a number.
pub(crate) fn after_name(before: &str) -> bool {
    let t = before.trim_end();
    let word_start = t
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_ident_continue(c))
        .last()
        .map(|(i, _)| i);
    let Some(at) = word_start else {
        return false;
    };
    let word = &t[at..];
    let raw = t[..at].ends_with("r#");
    word.chars().next().is_some_and(is_ident_start)
        && (raw
            || (!t[..at].ends_with('#')
                && !is_reserved(word)
                && (word != "map" || t[..at].ends_with('.'))))
}

/// Whether the lines of a `Name {` that ended a line (from line `from`) are the fields of a struct literal: a line at its
/// top level is `name: value`, or ends with `,`, or is only `..`. Otherwise the lines are read as the items of a block
/// argument (`f {` with expression lines); `T {` with only names on their own lines is turned into a struct literal when
/// compiling.
fn lines_are_fields(lines: &[&str], from: usize) -> bool {
    let mut stack = Vec::new();
    for raw in lines.iter().skip(from) {
        let t = strip_comment(raw.trim_start_matches([' ', '\t'])).trim_end();
        if t.is_empty() {
            continue;
        }
        if stack.is_empty() {
            if t.starts_with('}') {
                return false;
            }
            let word = first_word(t);
            let after = t[word.len()..].trim_start();
            if (!word.is_empty() && after.starts_with(':') && !after.starts_with("::")) || t == ".."
            {
                return true;
            }
        }
        count(t, 0, t.len(), false, true, &mut stack);
        if stack.is_empty() && t.ends_with(',') {
            return true;
        }
    }
    false
}

/// Whether `rest` (after the `{` of a block argument) is only its parameters `x, y =>`.
fn is_block_params(rest: &str) -> bool {
    let Some(names) = rest.trim().strip_suffix("=>") else {
        return false;
    };
    names.split(',').all(|n| {
        let n = n.trim();
        n.chars().next().is_some_and(is_ident_start) && n.chars().all(is_ident_continue)
    })
}

/// Whether a line (without its indent) goes on with the expression of the line before: `.` and a name or a number right
/// after it (`.map(…)`, `.0`), not `..`.
pub(crate) fn is_chain_line(t: &str) -> bool {
    t.strip_prefix('.')
        .is_some_and(|r| r.starts_with(|c: char| is_ident_start(c) || c.is_ascii_digit()))
}

/// Whether a line (without its indent) can only start a declaration, never go on with an expression: the word of a
/// declaration and what follows it (`label name`, not the field `label: x`), or an attribute.
fn starts_declaration(t: &str) -> bool {
    let word = first_word(t);
    let rest = &t[word.len()..];
    let next = rest.trim_start_matches([' ', '\t']);
    let named = next.len() < rest.len() && next.starts_with(is_ident_start);
    match word {
        "" => t.starts_with("#[") || t.starts_with("#!["),
        "pub" => named || rest.starts_with('('),
        "impl" => named || rest.starts_with('<'),
        "save" | "persistent" => named && first_word(next) == "var",
        "infix" => named && first_word(next) == "fn",
        "const" => named,
        _ => named && is_declaration(word),
    }
}

/// Where the lines of a value block end: the line of its last item (`None` if it has none) and the line of its `}`.
/// `from` is the line after the `{`.
/// `chains` is whether a line that starts with `.` goes on with the line before.
fn scan_block(lines: &[&str], from: usize, chains: bool) -> Option<(Option<usize>, usize)> {
    let mut stack = Vec::new();
    let mut last = None;
    for (j, raw) in lines.iter().enumerate().skip(from) {
        let t = raw.trim_start_matches([' ', '\t']);
        if t.is_empty() || t.starts_with("//") {
            continue;
        }
        if stack.is_empty() {
            if t.starts_with('}') {
                return Some((last, j));
            }
            if !(chains && last.is_some() && is_chain_line(t)) {
                last = Some(j);
            }
        }
        count(t, 0, t.len(), false, true, &mut stack);
    }
    None
}

/// Adds a physical line (number `no`) to the lines joined so far and counts its brackets. Returns the comment at its end,
/// which is left out. The spaces at the end are kept only when a string literal goes on to the next line.
fn push_line(
    text: &mut String,
    line: &str,
    no: u32,
    header: bool,
    open: &mut Vec<(char, usize)>,
    pend: &mut Pending,
) -> Option<Cmt> {
    let at = text.len();
    text.push_str(line.trim_end_matches('\r'));
    let all = (at, text.len());
    let comment = count_from(text, all, (header, false), open, pend).map(|c| {
        let comment = text[c..].trim_end().to_string();
        text.truncate(c);
        Cmt {
            line: no,
            text: comment,
            only: false,
        }
    });
    if !string_open(open) {
        text.truncate(text.trim_end().len());
    }
    comment
}

impl<'a> Parser<'a> {
    /// If a statement line (`raw`, line number `no`) ends with an open bracket, joins the following lines until the brackets
    /// close (2.10) and moves past them. `None` if the line does not continue. `start` is the byte position where counting
    /// begins.
    pub(crate) fn join_statement(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
        start: usize,
    ) -> PResult<Option<Joined>> {
        let t = &raw[off..];
        if !(is_statement_line(t)
            || super::decl::is_const_decl(t)
            || (self.core && is_bare_call_line(t))
            || (self.fn_body && !super::block::quote_shaped(t))
            || self
                .chain_next(strip_comment(raw).trim_end(), false)
                .is_some())
        {
            return Ok(None);
        }
        let mut open = Vec::new();
        count_brackets(raw, start, raw.len(), is_block_header(t), &mut open);
        self.join_lines(raw, no, off, open, is_block_header(t))
    }

    /// The header of a declaration over several lines, joined: the parameters of a `fn` or a `label` (with what is open in
    /// its one-line body) and a `where` clause that starts on the next line. `off` may be before `pub` and `const`.
    #[inline(never)]
    pub(crate) fn join_header(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
    ) -> PResult<Option<Joined>> {
        let mut at = off;
        if let Some((n, _)) = super::decl::pub_vis(&raw[at..]) {
            at += n;
        }
        for prefix in [super::decl::const_fn_prefix, super::decl::infix_prefix] {
            at += prefix(&raw[at..]).unwrap_or(0);
        }
        let mut open = Vec::new();
        if matches!(first_word(&raw[at..]), "fn" | "label") && raw[at..].contains('(') {
            count_brackets(raw, at, raw.len(), true, &mut open);
        }
        let joined = if open.is_empty() {
            None
        } else {
            self.join_lines(raw, no, at, open, true)?
        };
        Ok(self.join_where(raw, no, joined))
    }

    /// Adds the lines of a `where` clause (`where` / `T: C,` / `{`) to a header (`raw`, or `head` when it is already joined).
    fn join_where(&mut self, raw: &'a str, no: u32, head: Option<Joined>) -> Option<Joined> {
        let code = match &head {
            Some(j) => j.text.as_str(),
            None => strip_comment(raw).trim_end(),
        };
        if code.ends_with('{')
            || !self
                .lines
                .get(self.i)
                .is_some_and(|l| first_word(l.trim_start()) == "where")
        {
            return head;
        }
        let cmt = |raw: &str, line: u32| {
            let text = raw[strip_comment(raw).len()..].trim_end().to_string();
            let only = strip_comment(raw).trim().is_empty();
            (!text.is_empty()).then_some(Cmt { line, text, only })
        };
        let mut joined = head.unwrap_or_else(|| Joined {
            text: strip_comment(raw).trim_end().to_string(),
            segs: vec![Seg {
                start: 0,
                line: no,
                col_base: 0,
            }],
            comments: cmt(raw, no).into_iter().collect(),
            blocks: Vec::new(),
        });
        let Joined {
            text,
            segs,
            comments,
            ..
        } = &mut joined;
        let from = self.i;
        while self.i < self.lines.len() && self.i - from <= MAX_CONTINUATION_LINES {
            let raw = self.lines[self.i];
            let code = strip_comment(raw).trim_end();
            let stripped = code.trim_start_matches([' ', '\t']);
            // The signature of a trait has no `{`
            if stripped.starts_with('}') || starts_declaration(stripped) {
                break;
            }
            self.i += 1;
            comments.extend(cmt(raw, self.i as u32));
            text.push(' ');
            segs.push(Seg {
                start: text.len(),
                line: self.i as u32,
                col_base: (code.len() - stripped.len()) as u32,
            });
            text.push_str(stripped);
            if stripped.ends_with(['{', '}', ';']) {
                break;
            }
        }
        Some(joined)
    }

    /// Like [`Parser::join_statement`] for an option line of a `choice` (`「text」 #id => statement`): the brackets after the
    /// closing `」` are counted.
    pub(crate) fn join_option(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
    ) -> PResult<Option<Joined>> {
        let t = &raw[off..];
        if !t.starts_with('「') {
            return Ok(None);
        }
        let mut depth = 0u32;
        let mut escaped = false;
        for (i, c) in t.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '\\' => escaped = true,
                '「' => depth += 1,
                '」' => {
                    depth -= 1;
                    if depth == 0 {
                        return self.join_option_rest(raw, no, off + i + c.len_utf8());
                    }
                }
                _ => {}
            }
        }
        Ok(None)
    }

    /// The part of an option line after `」`: the condition, and the statement after `=>` if it is a statement line.
    fn join_option_rest(&mut self, raw: &'a str, no: u32, start: usize) -> PResult<Option<Joined>> {
        let mut open = Vec::new();
        let arrow = raw[start..].find("=>").map(|p| start + p);
        count_brackets(raw, start, arrow.unwrap_or(raw.len()), true, &mut open);
        if let Some(p) = arrow
            && open.is_empty()
            && (is_statement_line(raw[p + 2..].trim_start())
                || (self.core && is_bare_call_line(raw[p + 2..].trim_start())))
        {
            count_brackets(raw, p + 2, raw.len(), true, &mut open);
        }
        self.join_lines(raw, no, start, open, true)
    }

    /// Like [`Parser::join_statement`] for a line that is read as an expression (the value of a value block, an arm of a
    /// `match` expression): every bracket is counted.
    pub(crate) fn join_expr(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
    ) -> PResult<Option<Joined>> {
        let mut open = Vec::new();
        count_brackets(raw, off, raw.len(), false, &mut open);
        self.join_lines(raw, no, off, open, false)
    }

    /// Whether a line that starts with `.` goes on with the line before (2.7): in core language files and `fn` bodies.
    fn chains(&self) -> bool {
        self.core || self.fn_body
    }

    /// The index of the next line, when it goes on with `text` (the statement read so far, without a comment) by starting
    /// with `.`. Empty lines and comments between are passed over. `header` is whether the statement is a block statement,
    /// whose last `}` ends it.
    fn chain_next(&self, text: &str, header: bool) -> Option<usize> {
        if !self.chains()
            || text.is_empty()
            || text.ends_with([';', ',', '{'])
            || text.ends_with("=>")
            || (header && text.ends_with('}'))
        {
            return None;
        }
        let (j, t) = self
            .lines
            .iter()
            .enumerate()
            .skip(self.i)
            .map(|(j, l)| (j, l.trim_start_matches([' ', '\t'])))
            .find(|(_, t)| !t.trim_end().is_empty() && !t.starts_with("//"))?;
        is_chain_line(t).then_some(j)
    }

    /// The first of the lines `from..to` that closes the block around the statement whose first line is `from - 1`: a `}`
    /// indented less than the statement.
    fn enclosing_close(&self, from: usize, to: usize) -> Option<usize> {
        let indent = super::indent_len(self.lines[from - 1]);
        (from..to).find(|&j| {
            let at = super::indent_len(self.lines[j]);
            at < indent && self.lines[j][at..].starts_with('}')
        })
    }

    fn join_lines(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
        mut open: Vec<(char, usize)>,
        header: bool,
    ) -> PResult<Option<Joined>> {
        if open.is_empty()
            && self
                .chain_next(strip_comment(raw).trim_end(), header)
                .is_none()
        {
            return Ok(None);
        }
        // An `if` or a `match` of one line can have its `{` on a later one
        let mut pend = Vec::new();
        let mut before = Vec::new();
        count_from(
            raw,
            (off, raw.len()),
            (header, false),
            &mut before,
            &mut pend,
        );
        if before.len() != open.len() {
            pend.clear();
        }
        let mut first_open = open.first().copied().unwrap_or(('(', 0));
        // A string literal that goes on to the next line keeps the spaces at the end of the line
        let mut text = if string_open(&open) {
            raw.trim_end_matches('\r').to_string()
        } else {
            strip_comment(raw).trim_end().to_string()
        };
        let mut comments = Vec::new();
        let rest = &raw[strip_comment(raw).len()..];
        if !rest.is_empty() && !string_open(&open) {
            comments.push(Cmt {
                line: no,
                text: rest.trim_end().to_string(),
                only: false,
            });
        }
        let mut segs = vec![Seg {
            start: 0,
            line: no,
            col_base: 0,
        }];
        let mut blocks = Vec::new();
        // The first error inside a block read line by line (the statement is still read to its end)
        let mut failed = None;
        let mut used = 0;
        // The lines after an open `(` of a declaration are never text
        let core = self.core || matches!(first_word(&raw[off..]), "fn" | "label");
        let limit = if core {
            usize::MAX
        } else {
            MAX_CONTINUATION_LINES
        };
        loop {
            // The `{` of `else {` in a `let … else` whose head is written over lines opens a block of statements
            if let [(_, at)] = open[..]
                && failed.is_none()
                && text.get(at..).map(str::trim_end) == Some("{")
                && is_let_else_header(&text[off..])
            {
                break;
            }
            // A value block, the arms of a `match` or a block argument whose `{` ends the line (for a block argument, after
            // its parameters `x, y =>`) are read line by line
            while let Some(&(kind @ ('b' | 'm' | 'k' | 'l' | 'q' | 's'), at)) = open.last()
                && (text[at + 1..].trim().is_empty()
                    || (matches!(kind, 'k' | 's') && is_block_params(&text[at + 1..])))
            {
                // A `Name {` that ends the line is a block argument unless its lines are the fields of a struct literal
                if kind == 's'
                    && text[at + 1..].trim().is_empty()
                    && lines_are_fields(&self.lines, self.i)
                {
                    open.last_mut().expect("確かめた").0 = '{';
                    continue;
                }
                let jl = Line::joined(&text, no, segs.clone());
                let pos = jl.pos(at);
                open.pop();
                let (block, close) = if matches!(kind, 'k' | 's') {
                    let params = {
                        let mut ep = ExprParser::new(&jl, at + 1);
                        ep.block_params()?
                    };
                    self.read_block_arg_lines(pos, params)?
                } else if kind == 'l' {
                    self.read_loop_lines(pos, false)?
                } else if kind == 'q' {
                    self.read_loop_lines(pos, true)?
                } else {
                    self.read_block_lines(kind == 'm', pos)?
                };
                text.truncate(at);
                text.push(BLOCK_MARK);
                match block {
                    Ok(b) => blocks.push((at, b)),
                    Err(e) => {
                        failed.get_or_insert(e);
                    }
                }
                let tail = &close.raw[close.off..];
                let body = strip_comment(tail).trim_end();
                // `let pattern = f() {` … `} else {`: the `else` of `let … else` cannot follow a block argument read line
                // by line
                if matches!(kind, 'k' | 's') && first_word(body.trim_start()) == "else" {
                    failed.get_or_insert(PErr {
                        code: DiagCode::BlockArgumentInHead,
                        args: vec![("name", DiagArg::Str(callee_before(&text[..at])))],
                        pos,
                    });
                }
                segs.push(Seg {
                    start: text.len(),
                    line: close.no,
                    col_base: close.raw[..close.off].chars().count() as u32,
                });
                comments.extend(push_line(
                    &mut text, tail, close.no, header, &mut open, &mut pend,
                ));
            }
            if open.is_empty() {
                let next = self.chain_next(&text, header);
                if next.is_none() || used >= limit {
                    break;
                }
                first_open = ('(', 0);
            } else if first_open.1 == 0 && first_open.0 == '(' {
                first_open = open[0];
            }
            let declaration = core
                && !string_open(&open)
                && self
                    .lines
                    .get(self.i)
                    .is_some_and(|l| starts_declaration(l.trim_start_matches([' ', '\t'])));
            if self.i >= self.lines.len() || used >= limit || declaration {
                if let Some(&(_, at)) = open.iter().find(|(k, _)| matches!(k, '"' | 'R')) {
                    // Go on reading at the line after the one where the string starts, so that the lines after it are
                    // still checked
                    let line = segs
                        .iter()
                        .rev()
                        .find(|s| s.start <= at)
                        .map_or(no, |s| s.line);
                    self.i = self.i.min(line as usize);
                    let jl = Line::joined(&text, no, segs.clone());
                    return err(DiagCode::UnterminatedString, vec![], jl.pos(at));
                }
                if declaration {
                    self.i = self.enclosing_close(no as usize, self.i).unwrap_or(self.i);
                }
                self.bracket_at_eof |= self.i >= self.lines.len();
                return err(
                    DiagCode::UnclosedBracket,
                    vec![("open", DiagArg::Str(first_open.0.to_string()))],
                    Line::joined(&text, no, segs.clone()).pos(first_open.1),
                );
            }
            let r = self.lines[self.i];
            let line_no = self.i as u32 + 1;
            self.i += 1;
            used += 1;
            // A line inside a string literal: all of it up to the closing `"` is the string's (a newline before it)
            if string_open(&open) {
                text.push('\n');
                segs.push(Seg {
                    start: text.len(),
                    line: line_no,
                    col_base: 0,
                });
                comments.extend(push_line(
                    &mut text, r, line_no, header, &mut open, &mut pend,
                ));
                continue;
            }
            let stripped = r.trim_start_matches([' ', '\t']);
            if stripped.is_empty() {
                continue;
            }
            if stripped.starts_with("//") {
                comments.push(Cmt {
                    line: line_no,
                    text: stripped.trim_end().to_string(),
                    only: true,
                });
                continue;
            }
            if !(self.chains() && is_chain_line(stripped)) {
                text.push(' ');
            }
            segs.push(Seg {
                start: text.len(),
                line: line_no,
                col_base: (r.len() - stripped.len()) as u32,
            });
            comments.extend(push_line(
                &mut text, stripped, line_no, header, &mut open, &mut pend,
            ));
        }
        if let Some(e) = failed {
            return Err(e);
        }
        Ok(Some(Joined {
            text,
            segs,
            comments,
            blocks,
        }))
    }

    /// Reads, line by line, a value block (`arms` false) or the arms of a `match` expression whose `{` (at `open`) ended the
    /// line before. Returns them and the line of the closing `}`.
    /// The outer error is for a block that does not end; the inner one for an error in a block that ends.
    fn read_block_lines(&mut self, arms: bool, open: Pos) -> PResult<(PResult<VBlock>, Close<'a>)> {
        if self.depth >= MAX_BLOCK_DEPTH {
            self.i = self.lines.len();
            self.aborted = true;
            return err(
                DiagCode::BlockTooDeep,
                vec![("limit", DiagArg::Int(i64::from(MAX_BLOCK_DEPTH)))],
                open,
            );
        }
        self.depth += 1;
        let r = if arms {
            self.arm_lines(open)
        } else {
            self.value_block_lines(open)
        };
        self.depth -= 1;
        r
    }

    fn value_block_lines(&mut self, open: Pos) -> PResult<(PResult<VBlock>, Close<'a>)> {
        let start = self.i;
        let Some((last, close)) = scan_block(&self.lines, self.i, self.chains()) else {
            self.i = self.lines.len();
            return err(DiagCode::UnterminatedBlock, vec![], open);
        };
        let closed = |p: &mut Self| {
            p.i = close + 1;
            let raw = p.lines[close];
            Close {
                raw,
                no: close as u32 + 1,
                off: indent_len(raw) + 1,
            }
        };
        let Some(last) = last else {
            let c = closed(self);
            return Ok((err(DiagCode::ValueBlockWithoutValue, vec![], open), c));
        };
        let mut stmts = Vec::new();
        while self.i < last {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let off = indent_len(raw);
            let t = &raw[off..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            let joined = match self.join_statement(raw, no, off, off) {
                Ok(j) => j,
                Err(e) => {
                    self.push(e);
                    continue;
                }
            };
            let end = self.lines[self.i - 1];
            let line = match &joined {
                Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
                None => Line::new(raw, no),
            };
            match self.parse_stmt(&line, off) {
                Ok(Some(s)) => stmts.push(s),
                Ok(None) => {}
                Err(e) => {
                    if starts_block(first_word(t)) && opens_block(end) {
                        self.skip_block();
                    }
                    self.push(e);
                }
            }
        }
        if self.i != last {
            let c = closed(self);
            return Ok((err(DiagCode::ValueBlockWithoutValue, vec![], open), c));
        }
        let raw = self.lines[last];
        let no = last as u32 + 1;
        self.i = last + 1;
        let off = indent_len(raw);
        let t = &raw[off..];
        let word = first_word(t);
        // The last line gives the value, so `true`, `false` and `Self` start an expression there (as in a `fn` body)
        if !matches!(word, "let" | "if" | "match" | "true" | "false" | "Self")
            && !super::is_exit_word(word)
            && is_statement_line(t)
            && place_use(&t[word.len()..]) != Some(PlaceUse::Method)
        {
            let c = closed(self);
            return Ok((
                err(
                    DiagCode::ValueBlockWithoutValue,
                    vec![],
                    Line::new(raw, no).pos(off),
                ),
                c,
            ));
        }
        let joined = match self.join_expr(raw, no, off) {
            Ok(j) => j,
            Err(e) => {
                let c = closed(self);
                return Ok((Err(e), c));
            }
        };
        let line = match &joined {
            Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            None => Line::new(raw, no),
        };
        let mut ep = ExprParser::new(&line, off);
        let item = ep
            .block_items(open)
            .and_then(|b| ep.expect_end().map(|()| b));
        let stray = self.i;
        let c = closed(self);
        let mut b = match item {
            Ok(b) => b,
            Err(e) => return Ok((Err(e), c)),
        };
        if stray != close {
            let raw = self.lines[stray];
            let off = indent_len(raw);
            let e = unexpected(
                first_word(&raw[off..]),
                Line::new(raw, stray as u32 + 1).pos(off),
            );
            return Ok((e, c));
        }
        let lets = stmts.len();
        stmts.append(&mut b.stmts);
        b.stmts = stmts;
        b.pos = open;
        b.src = Src(Some(SrcLines {
            start,
            last,
            close,
            lets,
        }));
        Ok((Ok(VBlock::Block(b)), c))
    }

    /// Reads, line by line, the items of a block argument whose `{` (at `open`) ended the line before. Returns them and the
    /// line of the closing `}`.
    fn read_block_arg_lines(
        &mut self,
        open: Pos,
        params: Vec<(String, Pos)>,
    ) -> PResult<(PResult<VBlock>, Close<'a>)> {
        let start = self.i;
        self.block_args += 1;
        let (body, close) = self.parse_block(open);
        self.block_args -= 1;
        let Some(close) = close else {
            return err(DiagCode::UnterminatedBlock, vec![], open);
        };
        let lines = SrcLines {
            start,
            last: start,
            close: close.no as usize - 1,
            lets: 0,
        };
        let b = crate::syntax::ast::BlockArg {
            params,
            body,
            callee: String::new(),
            pos: open,
            src: Src(Some(lines)),
            value: false,
            bare: false,
        };
        Ok((Ok(VBlock::Arg(b)), close))
    }

    /// Reads, line by line, the body of a `loop` expression whose `{` (at `open`) ended the line before (statements, also
    /// inside a block argument). Returns it as a block argument without parameters, and the line of the closing `}`.
    /// With `values` (a labeled block), its lines that are not statements are expressions, as in a `fn`.
    fn read_loop_lines(
        &mut self,
        open: Pos,
        values: bool,
    ) -> PResult<(PResult<VBlock>, Close<'a>)> {
        let start = self.i;
        let args = core::mem::replace(&mut self.block_args, 0);
        let fn_body = self.fn_body;
        self.fn_body |= values;
        let (body, close) = self.parse_block(open);
        self.fn_body = fn_body;
        self.block_args = args;
        let Some(close) = close else {
            return err(DiagCode::UnterminatedBlock, vec![], open);
        };
        let lines = SrcLines {
            start,
            last: start,
            close: close.no as usize - 1,
            lets: 0,
        };
        let b = crate::syntax::ast::BlockArg {
            params: Vec::new(),
            body,
            callee: String::new(),
            pos: open,
            src: Src(Some(lines)),
            value: false,
            bare: false,
        };
        Ok((Ok(VBlock::Arg(b)), close))
    }

    fn arm_lines(&mut self, open: Pos) -> PResult<(PResult<VBlock>, Close<'a>)> {
        let start = self.i;
        let mut arms = Vec::new();
        while self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let off = indent_len(raw);
            let t = &raw[off..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if t.starts_with('}') {
                let lines = SrcLines {
                    start,
                    last: start,
                    close: self.i - 1,
                    lets: 0,
                };
                return Ok((
                    Ok(VBlock::Arms(arms, lines)),
                    Close {
                        raw,
                        no,
                        off: off + 1,
                    },
                ));
            }
            let joined = match self.join_expr(raw, no, off) {
                Ok(j) => j,
                Err(e) => {
                    self.push(e);
                    arms.push(error_arm(Line::new(raw, no).pos(off)));
                    continue;
                }
            };
            let line = match &joined {
                Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
                None => Line::new(raw, no),
            };
            let mut ep = ExprParser::new(&line, off);
            match ep.arms_to_end() {
                Ok(mut a) => arms.append(&mut a),
                Err(e) => {
                    self.push(e);
                    arms.push(error_arm(line.pos(off)));
                }
            }
        }
        if !self.aborted {
            self.push(PErr {
                code: DiagCode::UnterminatedBlock,
                args: vec![],
                pos: open,
            });
        }
        self.aborted = true;
        err(DiagCode::UnterminatedBlock, vec![], open)
    }
}

/// The callee as written before the `(…)` that ends `text` (`gfx::moved` for `… = gfx::moved(1, 2)`).
fn callee_before(text: &str) -> String {
    let t = text.trim_end();
    let mut depth = 0usize;
    let mut open = None;
    for (i, c) in t.char_indices().rev() {
        match c {
            ')' => depth += 1,
            // An unclosed `(` (broken input) is not the call's
            '(' if depth == 0 => {}
            '(' => {
                depth -= 1;
                if depth == 0 {
                    open = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let head = &t[..open.unwrap_or(t.len())];
    let start = head
        .char_indices()
        .rev()
        .find(|&(_, c)| !(c.is_alphanumeric() || c == '_' || c == '.' || c == ':'))
        .map_or(0, |(i, c)| i + c.len_utf8());
    head[start..].to_string()
}

/// The arm put in place of one that could not be read.
fn error_arm(pos: Pos) -> crate::syntax::ast::ExprArm {
    crate::syntax::ast::ExprArm {
        pattern: crate::syntax::ast::Pattern::Error(pos),
        guard: None,
        body: crate::syntax::ast::ValueBlock {
            stmts: Vec::new(),
            value: Some(crate::syntax::ast::Expr::Tuple(Vec::new(), pos)),
            pos,
            src: Src::default(),
        },
        pos,
    }
}
