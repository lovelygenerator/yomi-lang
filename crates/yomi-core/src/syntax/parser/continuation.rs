//! Statements whose expressions continue over several physical lines (an open bracket at the end of a line).

use super::*;
use crate::syntax::ast::{Src, SrcLines};

/// The most continuation lines after the first line.
const MAX_CONTINUATION_LINES: usize = 256;

/// The physical lines of one statement, joined into one line.
pub(crate) struct Joined {
    pub text: String,
    pub segs: Vec<Seg>,
    /// The comments of the physical lines (dropped from `text`), in order.
    pub comments: Vec<Cmt>,
    /// The blocks read line by line, by the position of their mark in `text`.
    pub blocks: Vec<(usize, VBlock)>,
}

/// A comment inside a statement over several lines.
pub(crate) struct Cmt {
    pub line: u32,
    pub text: String,
    /// The line has nothing but the comment.
    pub only: bool,
}

/// Whether the first line of a block statement: its `{` at the outermost level opens the block, not a literal.
pub(crate) fn is_block_header(t: &str) -> bool {
    let word = first_word(t);
    word == "else" || starts_block(word) || is_let_else_header(t) || is_label_call_header(t)
}

/// Whether the line is a label call that opens its block: `call f() {`, `call f() { a =>`, `let x = call f() {`,
/// `x = call f() {`.
pub(crate) fn is_label_call_header(t: &str) -> bool {
    let head = strip_comment(t).trim_end();
    let opens = head.ends_with('{') || head.strip_suffix("=>").and_then(|h| h.rfind('{')).is_some();
    if !opens {
        return false;
    }
    if first_word(t) == "call" {
        return true;
    }
    let mut rest = head;
    while let Some(i) = rest.find("call") {
        let before = rest[..i].trim_end();
        let after = &rest[i + 4..];
        if before.ends_with('=') && !before.ends_with("==") && after.starts_with([' ', '\t']) {
            return true;
        }
        rest = after;
    }
    false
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
    })
}

/// Whether a line is classified as a statement line (②③ of 2.1), so that its brackets are counted.
pub(crate) fn is_statement_line(t: &str) -> bool {
    if t.starts_with('@') {
        return true;
    }
    let word = first_word(t);
    if word.is_empty() {
        return false;
    }
    if is_reserved(word) {
        return true;
    }
    let after = &t[word.len()..];
    if assign_op_at(after).is_some() {
        return true;
    }
    (after.starts_with(['.', '[']) || after.starts_with("::"))
        && (STATEMENT_METHODS
            .iter()
            .any(|m| after.contains(&format!(".{m}(")))
            || has_assignment(after))
}

/// Whether there is an `=` that is not part of `==`, `=>`, `<=`, `>=` or `!=`.
fn has_assignment(s: &str) -> bool {
    let b = s.as_bytes();
    (0..b.len()).any(|i| {
        // `<<=` and `>>=` are assignments, `<=` and `>=` are not
        let shift = i >= 2 && matches!(&b[i - 2..i], b"<<" | b">>");
        b[i] == b'='
            && !matches!(b.get(i + 1), Some(b'=' | b'>'))
            && (shift || !(i > 0 && matches!(b[i - 1], b'=' | b'!' | b'<' | b'>')))
    })
}

/// Counts the brackets of `text[from..to]` into `open` (the unclosed ones, with byte positions). Strings (including the
/// `${ }` in them) and comments are skipped. With `header`, a `{` while nothing is open (and the `{` of `.each {`) opens a
/// block and is not counted; with `all`, every bracket is counted.
///
/// A `{` that opens a value block (after `if`, `if let … =`, `else` or `=>`) is kept as `b`, the `{` of a `match`
/// expression as `m`, and other ones as `{`.
fn count_brackets(text: &str, from: usize, to: usize, header: bool, open: &mut Vec<(char, usize)>) {
    count(text, from, to, header, false, open);
}

fn count(
    text: &str,
    from: usize,
    to: usize,
    header: bool,
    all: bool,
    open: &mut Vec<(char, usize)>,
) {
    let mut in_str = false;
    let mut esc = false;
    // The number of open brackets outside each `${` that is open inside a string
    let mut interps: Vec<usize> = Vec::new();
    // A pending `if`/`else` (`b`) or `match` (`m`): its depth, kind, and whether the `=` of `if let` is still to come
    let mut pend: Option<(usize, char, bool)> = None;
    // The depth of a `=>` right before (only whitespace after it so far)
    let mut arrow: Option<usize> = None;
    let b = text.as_bytes();
    let mut i = from;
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
                interps.push(open.len());
                open.push(('{', i + 1));
                in_str = false;
                i += 1;
            }
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 {
            let prev_word =
                i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] >= 0x80);
            let mut end = i;
            while end < to && (b[end].is_ascii_alphanumeric() || b[end] == b'_' || b[end] >= 0x80) {
                end += 1;
            }
            if !prev_word {
                let depth = open.len();
                match &text[i..end] {
                    "if" | "else" => pend = Some((depth, 'b', false)),
                    "match" => pend = Some((depth, 'm', false)),
                    "let" => {
                        if let Some((d, 'b', false)) = pend
                            && d == depth
                        {
                            pend = Some((d, 'b', true));
                        }
                    }
                    _ => {}
                }
            }
            arrow = None;
            i = end;
            continue;
        }
        match c {
            b' ' | b'\t' => {}
            b'"' => {
                in_str = true;
                arrow = None;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => return,
            b'=' if b.get(i + 1) == Some(&b'>') => {
                pend = None;
                arrow = Some(open.len());
                i += 2;
                continue;
            }
            b'=' => {
                let compare = matches!(b.get(i + 1), Some(b'='))
                    || (i > 0 && matches!(b[i - 1], b'=' | b'!' | b'<' | b'>'));
                if !compare
                    && let Some((d, k, true)) = pend
                    && d == open.len()
                {
                    pend = Some((d, k, false));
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
                    match pend {
                        Some((d, k, false)) if d == depth => k,
                        _ if after_call => 'k',
                        _ => '{',
                    }
                };
                pend = None;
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
                    *o == want || (want == '{' && matches!(o, 'b' | 'm' | 'k'))
                }) {
                    open.pop();
                    if c == b'}' && interps.last() == Some(&open.len()) {
                        interps.pop();
                        in_str = true;
                    }
                }
            }
            _ => arrow = None,
        }
        i += 1;
    }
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

/// Where the lines of a value block end: the line of its last item (`None` if it has none) and the line of its `}`.
/// `from` is the line after the `{`.
fn scan_block(lines: &[&str], from: usize) -> Option<(Option<usize>, usize)> {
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
            last = Some(j);
        }
        count(t, 0, t.len(), false, true, &mut stack);
    }
    None
}

impl<'a> Parser<'a> {
    /// If a statement line (`raw`, line number `no`) ends with an open bracket, joins the following lines until the brackets
    /// close (2.8) and moves past them. `None` if the line does not continue. `start` is the byte position where counting
    /// begins.
    pub(crate) fn join_statement(
        &mut self,
        raw: &'a str,
        no: u32,
        off: usize,
        start: usize,
    ) -> PResult<Option<Joined>> {
        let t = &raw[off..];
        if !(is_statement_line(t) || super::decl::is_const_decl(t)) {
            return Ok(None);
        }
        let mut open = Vec::new();
        count_brackets(raw, start, raw.len(), is_block_header(t), &mut open);
        self.join_lines(raw, no, open, is_block_header(t))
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
            && is_statement_line(raw[p + 2..].trim_start())
        {
            count_brackets(raw, p + 2, raw.len(), true, &mut open);
        }
        self.join_lines(raw, no, open, true)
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
        self.join_lines(raw, no, open, false)
    }

    fn join_lines(
        &mut self,
        raw: &'a str,
        no: u32,
        mut open: Vec<(char, usize)>,
        header: bool,
    ) -> PResult<Option<Joined>> {
        if open.is_empty() {
            return Ok(None);
        }
        let first_open = open[0];
        let mut text = strip_comment(raw).trim_end().to_string();
        let mut comments = Vec::new();
        let rest = &raw[strip_comment(raw).len()..];
        if !rest.is_empty() {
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
        let first = Line::new(raw, no);
        let unclosed = |at: usize| {
            err(
                DiagCode::UnclosedBracket,
                vec![("open", DiagArg::Str(first_open.0.to_string()))],
                first.pos(at),
            )
        };
        let mut used = 0;
        loop {
            // A value block, the arms of a `match` or a block argument whose `{` ends the line (for a block argument, after
            // its parameters `x, y =>`) are read line by line
            while let Some(&(kind @ ('b' | 'm' | 'k'), at)) = open.last()
                && (text[at + 1..].trim().is_empty()
                    || (kind == 'k' && is_block_params(&text[at + 1..])))
            {
                let jl = Line::joined(&text, no, segs.clone());
                let pos = jl.pos(at);
                open.pop();
                let (block, close) = if kind == 'k' {
                    let params = {
                        let mut ep = ExprParser::new(&jl, at + 1);
                        ep.block_params()?
                    };
                    self.read_block_arg_lines(pos, params)?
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
                if kind == 'k' && first_word(body.trim_start()) == "else" {
                    failed.get_or_insert(PErr {
                        code: DiagCode::BlockArgumentInHead,
                        args: vec![("name", DiagArg::Str(callee_before(&text[..at])))],
                        pos,
                    });
                }
                let rest = &tail[strip_comment(tail).len()..];
                if !rest.is_empty() {
                    comments.push(Cmt {
                        line: close.no,
                        text: rest.trim_end().to_string(),
                        only: false,
                    });
                }
                segs.push(Seg {
                    start: text.len(),
                    line: close.no,
                    col_base: close.raw[..close.off].chars().count() as u32,
                });
                let at = text.len();
                text.push_str(body);
                count_brackets(&text, at, text.len(), header, &mut open);
            }
            if open.is_empty() {
                break;
            }
            if self.i >= self.lines.len() || used >= MAX_CONTINUATION_LINES {
                return unclosed(first_open.1);
            }
            let r = self.lines[self.i];
            let line_no = self.i as u32 + 1;
            self.i += 1;
            used += 1;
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
            text.push(' ');
            segs.push(Seg {
                start: text.len(),
                line: line_no,
                col_base: (r.len() - stripped.len()) as u32,
            });
            let body = strip_comment(stripped).trim_end();
            let rest = &stripped[strip_comment(stripped).len()..];
            if !rest.is_empty() {
                comments.push(Cmt {
                    line: line_no,
                    text: rest.trim_end().to_string(),
                    only: false,
                });
            }
            let at = text.len();
            text.push_str(body);
            count_brackets(&text, at, text.len(), header, &mut open);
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
        let Some((last, close)) = scan_block(&self.lines, self.i) else {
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
        if !matches!(word, "let" | "if" | "match") && is_statement_line(t) {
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
                Err(e) => self.push(e),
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
