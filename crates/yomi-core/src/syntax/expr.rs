//! Parsing expressions (reads through one line by character position).

use crate::prelude::*;

use alloc::borrow::Cow;

use super::ast::{
    BinOp, CallSpans, CommandCall, Expr, FieldInit, InterpLoc, Lambda, LambdaParam, Pattern, Pos,
    Sep, StrPart, TextLoc, Turbofish, TyName, TypeArgs, TypeRef, UnOp,
};
use super::keywords::is_reserved;
use crate::diag::{DiagArg, DiagCode};
use crate::value::finite_float;

mod branch;
mod call;
mod error;
mod line;
mod literal;
mod pattern;
mod turbofish;
mod ty;
pub(crate) use ty::MUT_REF_TYPE;

pub(crate) use crate::base::ident::{is_ident_continue, is_ident_start};
pub(crate) use error::*;
pub(crate) use line::*;

/// The leading identifier (empty if none).
/// A name of a version namespace (`v2`): `v` followed by digits.
pub(crate) fn is_version_name(name: &str) -> bool {
    name.strip_prefix('v')
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn first_word(s: &str) -> &str {
    let b = s.as_bytes();
    // A raw identifier (`r#jump`) is one word, which is never a reserved word
    let raw = match b {
        [b'r', b'#', ..] if s[2..].starts_with(is_ident_start) => 2,
        _ => 0,
    };
    if b.get(raw).is_some_and(u8::is_ascii_digit) {
        return "";
    }
    let mut end = raw;
    while end < b.len() && ASCII_WORD[usize::from(b[end])] {
        end += 1;
    }
    if b.get(end).is_some_and(|c| !c.is_ascii()) {
        let is_word = |(i, c)| match i {
            0 => is_ident_start(c),
            _ => is_ident_continue(c),
        };
        end = s[raw..]
            .char_indices()
            .find(|&x| !is_word(x))
            .map_or(s.len(), |(i, _)| raw + i);
    }
    &s[..end]
}

/// The ASCII characters that a word is made of (most words have no others).
static ASCII_WORD: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < 128 {
        table[i] = (i as u8).is_ascii_alphanumeric() || i as u8 == b'_';
        i += 1;
    }
    table
};

/// The expression parser.
pub(crate) struct ExprParser<'a> {
    pub line: &'a Line<'a>,
    pub pos: usize,
    /// The remaining number of expression nodes that can be made (so deep nesting and long chains do not exhaust the stack).
    /// The elements that `,` separates (of a list, a map, a struct literal and the arguments of a call) are not on the
    /// stack at the same time, so each of them starts from what is left at its literal.
    budget: u32,
    /// The nesting depth of parentheses and unary operators.
    nest: u32,
    /// If true, `name {` is not read as a struct literal (in the headers of `if`, `while` and `match`, where `{` starts a
    /// block; it can be read again inside `( )`, `[ ]` and call arguments).
    pub no_struct: bool,
    /// In the head of `let … else`: a block argument closed on the line is followed by `else` (not by `{`).
    pub head_else: bool,
    /// If true, type names can have a version prefix and a module path (`v2::story::ch1.Item`), as in `migrate` blocks.
    pub schema_names: bool,
    /// Whether the last identifier read was written as a raw identifier (`r#jump`), which may be a reserved word.
    pub raw_ident: bool,
}

/// The maximum number of nodes in one expression, without those of the elements before the one being read.
pub(crate) const MAX_EXPR_NODES: u32 = 200;

/// The maximum nesting of parentheses and unary operators.
const MAX_EXPR_NEST: u32 = 24;

// Precedence levels of the binary operators (`parse_binary`), from loosest to tightest.
const LEVEL_OR: u8 = 1;
const LEVEL_AND: u8 = 2;
const LEVEL_EQ: u8 = 3;
const LEVEL_CMP: u8 = 4;
const LEVEL_INFIX: u8 = 5;
const LEVEL_BIT_OR: u8 = 6;
const LEVEL_BIT_XOR: u8 = 7;
const LEVEL_BIT_AND: u8 = 8;
const LEVEL_SHIFT: u8 = 9;
const LEVEL_ADD: u8 = 10;
const LEVEL_MUL: u8 = 11;

/// A binary operator, or the name of an infix call.
enum BinTok {
    Op(BinOp),
    Name(String),
}

impl<'a> ExprParser<'a> {
    /// Makes a reader that reads an expression from `pos` (bytes).
    pub fn new(line: &'a Line<'a>, pos: usize) -> Self {
        Self {
            line,
            pos,
            budget: MAX_EXPR_NODES,
            nest: 0,
            no_struct: false,
            head_else: false,
            schema_names: false,
            raw_ident: false,
        }
    }

    /// A parser for the header expressions of `if`, `while` and `match` (does not read `name {` as a struct literal).
    pub fn new_header(line: &'a Line<'a>, pos: usize) -> Self {
        let mut p = Self::new(line, pos);
        p.no_struct = true;
        p
    }

    /// Makes one expression node. An error if the limit is exceeded.
    fn nest_in(&mut self, pos: Pos) -> PResult<()> {
        if self.nest >= MAX_EXPR_NEST {
            return err(
                DiagCode::TooDeep,
                vec![("limit", DiagArg::Int(i64::from(MAX_EXPR_NEST)))],
                pos,
            );
        }
        self.nest += 1;
        Ok(())
    }

    /// Counts one expression node. `ExprTooLong` if there are too many.
    fn node(&mut self, pos: Pos) -> PResult<()> {
        if self.budget == 0 {
            return err(
                DiagCode::ExprTooLong,
                vec![("limit", DiagArg::Int(i64::from(MAX_EXPR_NODES)))],
                pos,
            );
        }
        self.budget -= 1;
        Ok(())
    }

    pub fn here(&self) -> Pos {
        self.line.pos(self.pos)
    }

    /// The remaining unread string.
    pub fn rest(&self) -> &'a str {
        &self.line.text[self.pos..]
    }

    /// The next character (without advancing).
    pub fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Reads the next character and advances.
    pub fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    /// Skips whitespace (half-width spaces and tabs). A full-width space is an error.
    pub fn skip_ws(&mut self) -> PResult<()> {
        while let Some(c) = self.peek() {
            match c {
                ' ' | '\t' => {
                    self.pos += 1;
                }
                '\u{3000}' => return err(DiagCode::FullWidthSpace, vec![], self.here()),
                _ => break,
            }
        }
        Ok(())
    }

    /// Whether, after whitespace, it is the end of the line or a comment.
    pub fn at_end(&mut self) -> PResult<bool> {
        self.skip_ws()?;
        Ok(self.rest().is_empty() || self.rest().starts_with("//"))
    }

    /// Requires the end of the line (or a comment).
    pub fn expect_end(&mut self) -> PResult<()> {
        if self.at_end()? {
            Ok(())
        } else {
            unexpected(&self.found_here(), self.here())
        }
    }

    /// The unexpected token at the current position (a whole word for words, otherwise one character).
    pub fn found_here(&self) -> String {
        let rest = self.rest();
        let word_len = rest
            .char_indices()
            .take_while(|&(i, c)| {
                if i == 0 {
                    is_ident_start(c)
                } else {
                    is_ident_continue(c)
                }
            })
            .map(|(i, c)| i + c.len_utf8())
            .last();
        match word_len {
            Some(n) => rest[..n].to_string(),
            None => rest.chars().next().map(String::from).unwrap_or_default(),
        }
    }

    /// Requires one character (skips preceding whitespace).
    pub fn expect_char(&mut self, ch: char) -> PResult<()> {
        self.skip_ws()?;
        if self.peek() == Some(ch) {
            self.pos += ch.len_utf8();
            Ok(())
        } else {
            unexpected_char(self.peek(), self.here())
        }
    }

    /// Reads an identifier (skips whitespace first).
    pub fn ident(&mut self) -> PResult<Option<(String, Pos)>> {
        self.skip_ws()?;
        let at = self.pos;
        self.raw_ident = self.rest().starts_with("r#")
            && self.rest()[2..].chars().next().is_some_and(is_ident_start);
        if self.raw_ident {
            self.pos += 2;
        }
        let start = self.pos;
        match self.peek() {
            Some(c) if is_ident_start(c) => {
                self.bump();
                while let Some(c) = self.peek() {
                    if is_ident_continue(c) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                // Identifiers are handled after normalizing to NFC (positions are the columns as written)
                let name = crate::base::ident::normalize_name(&self.line.text[start..self.pos]);
                if self.raw_ident && matches!(name.as_str(), "self" | "Self" | "_") {
                    return unexpected(&format!("r#{name}"), self.line.pos(at));
                }
                Ok(Some((name, self.line.pos(at))))
            }
            _ => Ok(None),
        }
    }

    /// Requires an identifier. Reserved words and the built-in names that make values (`Some`, `None`, `Ok`, `Err`) are
    /// not allowed.
    /// Reads the first word of a path: a name, or `self` followed by `::` (this module: `self::next`).
    pub fn expect_path_head(&mut self) -> PResult<(String, Pos)> {
        self.skip_ws()?;
        let r = self.rest();
        if r.starts_with("self::") {
            let p = self.here();
            self.pos += 4;
            return Ok(("self".to_string(), p));
        }
        self.expect_name()
    }

    pub fn expect_name(&mut self) -> PResult<(String, Pos)> {
        match self.ident()? {
            Some((n, p)) if super::keywords::is_builtin_value_name(&n) => {
                err(DiagCode::BuiltinName, vec![("name", DiagArg::Str(n))], p)
            }
            Some((n, p)) if !is_reserved(&n) || self.raw_ident => Ok((n, p)),
            Some((n, p)) => unexpected(&n, p),
            None => unexpected_char(self.peek(), self.here()),
        }
    }

    /// Reads `mut` followed by a name (after spaces), returning the position of `mut`. Leaves the position as it was when
    /// it is not there.
    #[inline(never)]
    pub fn eat_mut(&mut self) -> PResult<Option<Pos>> {
        let save = self.pos;
        self.skip_ws()?;
        let r = self.rest();
        if r.starts_with("mut")
            && r[3..].starts_with([' ', '\t'])
            && r[3..]
                .trim_start_matches([' ', '\t'])
                .starts_with(is_ident_start)
        {
            let p = self.here();
            self.pos += 3;
            return Ok(Some(p));
        }
        self.pos = save;
        Ok(None)
    }

    /// A field name: any identifier, reserved words included.
    pub fn expect_field_name(&mut self) -> PResult<(String, Pos)> {
        match self.ident()? {
            Some((n, p)) => Ok((n, p)),
            None => unexpected_char(self.peek(), self.here()),
        }
    }

    pub fn parse_expr(&mut self) -> PResult<Expr> {
        let left = self.parse_or()?;
        if self
            .rest()
            .trim_start_matches([' ', '\t', '\u{3000}'])
            .starts_with("..")
        {
            return self.range_tail(left);
        }
        Ok(left)
    }

    // Kept out of `parse_expr` so that deeply nested expressions use a small frame.
    #[inline(never)]
    fn range_tail(&mut self, left: Expr) -> PResult<Expr> {
        self.skip_ws()?;
        let pos = self.here();
        let inclusive = if self.rest().starts_with("..=") {
            true
        } else if !self.rest().starts_with("...") {
            false
        } else {
            return Ok(left);
        };
        self.pos += if inclusive { 3 } else { 2 };
        if self.range_end_missing()? {
            return err(DiagCode::OpenRangeNotAllowed, vec![], pos);
        }
        let right = self.parse_or()?;
        self.node(pos)?;
        self.skip_ws()?;
        if self.rest().starts_with("..") {
            return unexpected("..", self.here());
        }
        Ok(Expr::Range(Box::new(left), Box::new(right), inclusive, pos))
    }

    /// After `..`: whether the end of the range is not written (the expression ends here).
    fn range_end_missing(&mut self) -> PResult<bool> {
        self.skip_ws()?;
        Ok(
            matches!(self.peek(), None | Some(')' | ']' | '}' | ',' | ';'))
                || self.rest().starts_with("//"),
        )
    }

    /// `'label: loop {` in an expression (kept off the recursive path).
    #[inline(never)]
    fn labeled_loop_expr(&mut self, pos: Pos) -> PResult<Expr> {
        let (label, end) = crate::syntax::parser::block::loop_label_at(self.line, self.pos)?;
        self.pos = end;
        self.expect_char(':')?;
        self.skip_ws()?;
        let at = self.here();
        if self.peek() == Some(BLOCK_MARK)
            && let Some(VBlock::Arg(b)) = self.line.block_at(self.pos)
        {
            let b = b.clone();
            self.bump();
            return Ok(Expr::Loop(Box::new(crate::syntax::ast::LoopExpr {
                body: b.body,
                label: Some(Box::new(label)),
                block: true,
                pos,
                src: b.src,
            })));
        }
        if !self.eat_word("loop")? {
            return unexpected_char(self.peek(), at);
        }
        self.parse_loop_expr(pos, Some(Box::new(label)))
    }

    /// The `loop`, labeled block or block expression at the start of the text whose `{` ends its line: for the formatter.
    /// `Ok(None)` when there is none.
    #[cfg(feature = "fmt")]
    pub(crate) fn block_over_lines(&mut self) -> PResult<Option<Expr>> {
        let pos = self.here();
        let rest = self.rest();
        let mut after = rest;
        if after.starts_with('\'') {
            let Some((_, r)) = after[1..].split_once(':') else {
                return Ok(None);
            };
            if !after[1..after.len() - r.len() - 1]
                .chars()
                .all(|c| c == '_' || c.is_alphanumeric() || c.is_whitespace())
            {
                return Ok(None);
            }
            after = r.trim_start();
        }
        if first_word(after) == "loop" {
            after = after["loop".len()..].trim_start();
        }
        if !after.starts_with(BLOCK_MARK) {
            return Ok(None);
        }
        match self.peek() {
            Some('\'') => self.labeled_loop_expr(pos),
            Some(BLOCK_MARK) => self.block_expr(),
            _ => {
                self.eat_word("loop")?;
                self.parse_loop_expr(pos, None)
            }
        }
        .map(Some)
    }

    /// The arguments of `xs.drain(…)` after `(`: none, or one range whose ends may be left out (`..`, `a..`, `..b`).
    #[inline(never)]
    pub(crate) fn drain_args(&mut self) -> PResult<Vec<Expr>> {
        self.skip_ws()?;
        if self.peek() == Some(')') {
            self.bump();
            return Ok(Vec::new());
        }
        let arg = self.parse_index_until(')')?;
        self.skip_ws()?;
        self.expect_char(')')?;
        Ok(vec![arg])
    }

    /// The arguments of `x.get(…)` after `(`: one range whose ends may be left out (`s.get(2..)`), or the usual arguments.
    #[inline(never)]
    fn get_args(&mut self) -> PResult<Vec<Expr>> {
        let save = self.pos;
        if let Ok(arg @ Expr::OpenRange(..)) = self.parse_index_until(')') {
            self.skip_ws()?;
            if self.peek() == Some(')') {
                self.bump();
                return Ok(vec![arg]);
            }
        }
        self.pos = save;
        self.parse_call_args()
    }

    /// The index in `[ ]`: an expression, or a range with an end not written (`a..`, `..b`, `..=b`, `..`).
    #[inline(never)]
    fn parse_index(&mut self) -> PResult<Expr> {
        self.parse_index_until(']')
    }

    /// An expression, or a range with an end not written, before `close`.
    fn parse_index_until(&mut self, close: char) -> PResult<Expr> {
        self.skip_ws()?;
        let pos = self.here();
        if self.rest().starts_with("..") && !self.rest().starts_with("...") {
            let inclusive = self.rest().starts_with("..=");
            self.pos += if inclusive { 3 } else { 2 };
            if self.peek() == Some(close) && !inclusive {
                return Ok(Expr::OpenRange(None, None, false, pos));
            }
            let end = self.parse_or()?;
            return Ok(Expr::OpenRange(None, Some(Box::new(end)), inclusive, pos));
        }
        let left = self.parse_or()?;
        self.skip_ws()?;
        let at = self.here();
        if self.rest().starts_with("..")
            && !self.rest().starts_with("..=")
            && self.rest()[2..]
                .trim_start_matches([' ', '\t'])
                .starts_with(close)
        {
            self.pos += 2;
            self.skip_ws()?;
            return Ok(Expr::OpenRange(Some(Box::new(left)), None, false, at));
        }
        if self.rest().starts_with("..") {
            return self.range_tail(left);
        }
        Ok(left)
    }

    /// Skips whitespace and advances past `op` if present.
    pub fn eat(&mut self, op: &str) -> PResult<bool> {
        self.skip_ws()?;
        if self.rest().starts_with(op) {
            self.pos += op.len();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Reads only if it starts with `op` and is not immediately followed by `not_next`.
    fn eat_not_followed(&mut self, op: &str, not_next: &[char]) -> PResult<bool> {
        self.skip_ws()?;
        let rest = self.rest();
        if let Some(after) = rest.strip_prefix(op) {
            if after.chars().next().is_some_and(|c| not_next.contains(&c)) {
                return Ok(false);
            }
            self.pos += op.len();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn parse_or(&mut self) -> PResult<Expr> {
        self.parse_binary(LEVEL_OR)
    }

    /// An expression without `&&` and `||` outside parentheses (a term of a condition).
    pub(crate) fn parse_eq_level(&mut self) -> PResult<Expr> {
        self.parse_binary(LEVEL_EQ)
    }

    /// The binary operators and infix calls, by precedence climbing: an operand costs one frame of this function
    /// whatever the number of precedence levels (deep nesting stays within a small stack).
    ///
    /// From loosest to tightest: `||`, `&&`, `==` `!=` (not chained), `<` `<=` `>` `>=` (not chained), infix calls
    /// `left name right`, `|`, `^`, `&`, `<<` `>>`, `+` `-`, `*` `/` `%`. All the others are left associative.
    fn parse_binary(&mut self, min: u8) -> PResult<Expr> {
        let mut left = self.parse_unary()?;
        while let Some((op, level, pos)) = self.next_binop(min)? {
            let right = if level == LEVEL_MUL {
                self.parse_unary()
            } else if (LEVEL_BIT_OR..=LEVEL_SHIFT).contains(&level) {
                self.nest_in(pos)?;
                let right = self.parse_binary(level + 1);
                self.nest -= 1;
                right
            } else {
                self.parse_binary(level + 1)
            }?;
            if level == LEVEL_EQ || level == LEVEL_CMP {
                self.reject_chained(level, &right)?;
            }
            self.node(pos)?;
            left = match op {
                BinTok::Op(op) => Expr::Binary(op, Box::new(left), Box::new(right), pos),
                BinTok::Name(name) => Expr::Infix(name, Box::new(left), Box::new(right), pos),
            };
        }
        Ok(left)
    }

    /// Reads the binary operator or infix call name that follows, if it binds at least as tight as `min`. Leaves the
    /// position unchanged otherwise.
    #[inline(never)]
    fn next_binop(&mut self, min: u8) -> PResult<Option<(BinTok, u8, Pos)>> {
        self.skip_ws()?;
        let pos = self.here();
        let r = self.rest();
        let next = |i: usize| r[i..].chars().next();
        let (op, len, level) = if r.starts_with("||") {
            (BinOp::Or, 2, LEVEL_OR)
        } else if r.starts_with("&&") {
            (BinOp::And, 2, LEVEL_AND)
        } else if r.starts_with("==") {
            (BinOp::Eq, 2, LEVEL_EQ)
        } else if r.starts_with("!=") {
            (BinOp::Ne, 2, LEVEL_EQ)
        } else if r.starts_with("<=") {
            (BinOp::Le, 2, LEVEL_CMP)
        } else if r.starts_with(">=") {
            (BinOp::Ge, 2, LEVEL_CMP)
        } else if r.starts_with("<<") {
            if next(2) == Some('=') {
                return Ok(None);
            }
            (BinOp::Shl, 2, LEVEL_SHIFT)
        } else if r.starts_with(">>") {
            if next(2) == Some('=') {
                return Ok(None);
            }
            (BinOp::Shr, 2, LEVEL_SHIFT)
        } else if r.starts_with('<') {
            (BinOp::Lt, 1, LEVEL_CMP)
        } else if r.starts_with('>') {
            (BinOp::Gt, 1, LEVEL_CMP)
        } else if r.starts_with('&') && next(1) != Some('=') {
            (BinOp::BitAnd, 1, LEVEL_BIT_AND)
        } else if r.starts_with('^') && next(1) != Some('=') {
            (BinOp::BitXor, 1, LEVEL_BIT_XOR)
        } else if r.starts_with('|') && next(1) != Some('=') {
            (BinOp::BitOr, 1, LEVEL_BIT_OR)
        } else if r.starts_with('+') && next(1) != Some('=') {
            (BinOp::Add, 1, LEVEL_ADD)
        } else if r.starts_with('-') && !matches!(next(1), Some('=' | '>')) {
            (BinOp::Sub, 1, LEVEL_ADD)
        } else if r.starts_with('*') && next(1) != Some('=') {
            (BinOp::Mul, 1, LEVEL_MUL)
        } else if r.starts_with('/') && !matches!(next(1), Some('=' | '/')) {
            (BinOp::Div, 1, LEVEL_MUL)
        } else if r.starts_with('%') && next(1) != Some('=') {
            (BinOp::Rem, 1, LEVEL_MUL)
        } else if min <= LEVEL_INFIX {
            return self.infix_name();
        } else {
            return Ok(None);
        };
        if level < min {
            return Ok(None);
        }
        self.pos += len;
        Ok(Some((BinTok::Op(op), level, pos)))
    }

    /// Reads the name of an infix call `left name right`, when a name follows that is not a keyword and an operand
    /// follows it.
    fn infix_name(&mut self) -> PResult<Option<(BinTok, u8, Pos)>> {
        let back = self.pos;
        let Some((name, pos)) = self.ident()? else {
            self.pos = back;
            return Ok(None);
        };
        self.skip_ws()?;
        let starts_operand = self.peek().is_some_and(|c| {
            !matches!(c, '=' | ',' | ')' | ']' | '}' | ':' | ';' | '#' | '{' | '&')
        });
        if is_reserved(&name)
            || super::keywords::is_contextual(&name)
            || !starts_operand
            || self.rest().starts_with("=>")
            || self.rest().starts_with("//")
        {
            self.pos = back;
            return Ok(None);
        }
        Ok(Some((BinTok::Name(name), LEVEL_INFIX, pos)))
    }

    /// `a == b == c` and `a < b < c` are errors (at the second operator). `a == 1 and b == 2` reads `1 and b` as an infix
    /// call `right`: the error is `and`.
    #[cold]
    #[inline(never)]
    fn reject_chained(&mut self, level: u8, right: &Expr) -> PResult<()> {
        self.chained(level)
            .map_err(|e| crate::syntax::parser::foreign::in_operand(right).unwrap_or(e))
    }

    fn chained(&mut self, level: u8) -> PResult<()> {
        self.skip_ws()?;
        let r = self.rest();
        if level == LEVEL_EQ {
            if r.starts_with("==") || r.starts_with("!=") {
                return unexpected(&r[..2], self.here());
            }
        } else if (r.starts_with('<') && !r.starts_with("<<"))
            || (r.starts_with('>') && !r.starts_with(">>"))
        {
            let n = if r[1..].starts_with('=') { 2 } else { 1 };
            return unexpected(&r[..n], self.here());
        }
        Ok(())
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        let Some((op, pos)) = self.unary_op()? else {
            let e = self.parse_primary()?;
            return self.parse_postfix(e);
        };
        self.node(pos)?;
        self.nest_in(pos)?;
        let e = self.parse_unary();
        self.nest -= 1;
        Ok(Expr::Unary(op, Box::new(e?), pos))
    }

    /// Reads a prefix `-`, `+` or `!`.
    #[inline(never)]
    fn unary_op(&mut self) -> PResult<Option<(UnOp, Pos)>> {
        self.skip_ws()?;
        let pos = self.here();
        let op = if self.eat_not_followed("-", &['=', '>'])? {
            UnOp::Neg
        } else if self.eat_not_followed("+", &['='])? {
            UnOp::Pos
        } else if self.eat_not_followed("!", &['='])? {
            UnOp::Not
        } else {
            return Ok(None);
        };
        Ok(Some((op, pos)))
    }

    /// Skips the spaces before `.name` or `.0` (`xs.sorted() .len()`, also where a line ended), not those before `..`.
    fn skip_to_member(&mut self) {
        let rest = self.rest();
        let t = rest.trim_start_matches([' ', '\t']);
        if t.len() < rest.len() && crate::syntax::parser::continuation::is_chain_line(t) {
            self.pos += rest.len() - t.len();
        }
    }

    /// Reads postfix `.name`, `.name(expr, ...)` and `[expr]` as long as they continue.
    fn parse_postfix(&mut self, mut e: Expr) -> PResult<Expr> {
        loop {
            self.skip_to_member();
            match self.peek() {
                // A number literal followed by `.digits` (`1.5.2`) is not an element of a tuple
                Some('.')
                    if matches!(e, Expr::Int(..) | Expr::Float(..) | Expr::Fixed(..))
                        && self.rest()[1..].starts_with(|c: char| c.is_ascii_digit()) =>
                {
                    return unexpected(".", self.here());
                }
                Some('.') if self.rest()[1..].starts_with(|c: char| c.is_ascii_digit()) => {
                    let dot = self.here();
                    self.bump();
                    let (index, ipos) = self.tuple_index()?;
                    self.node(dot)?;
                    e = Expr::Field(Box::new(e), index, ipos, Sep::Dot);
                }
                Some('.') if self.rest()[1..].chars().next().is_some_and(is_ident_start) => {
                    let dot = self.here();
                    self.bump();
                    let (member, mpos) = self.ident()?.expect("識別子の始まりを確かめた");
                    self.node(dot)?;
                    if self.at_turbofish() {
                        e = self.turbofish_method(e, member, mpos)?;
                    } else if self.peek() == Some('(') {
                        self.nest_in(mpos)?;
                        self.bump();
                        let args = if chained_name(&member) == "drain" {
                            self.drain_args()
                        } else if chained_name(&member) == "get" {
                            self.get_args()
                        } else {
                            self.parse_call_args()
                        };
                        self.nest -= 1;
                        let mut args = args?;
                        self.block_arg_after(member.clone(), &mut args)?;
                        e = Expr::Method(Box::new(e), member, args, mpos, Sep::Dot);
                    } else if member != "each"
                        && let Some(b) = self.bare_block_arg(member.clone())?
                    {
                        e = Expr::Method(Box::new(e), member, vec![b], mpos, Sep::Dot);
                    } else {
                        e = Expr::Field(Box::new(e), member, mpos, Sep::Dot);
                    }
                }
                Some('[') => {
                    let at = self.here();
                    self.node(at)?;
                    self.nest_in(at)?;
                    self.bump();
                    let saved = core::mem::replace(&mut self.no_struct, false);
                    let idx = self.parse_index();
                    self.no_struct = saved;
                    self.nest -= 1;
                    let idx = idx?;
                    self.expect_char(']')?;
                    e = Expr::Index(Box::new(e), Box::new(idx), at);
                }
                Some('?') => {
                    let at = self.here();
                    // `join h?` could be read as `(join h)?` or `join (h?)`
                    if matches!(e, Expr::Method(_, _, _, _, Sep::Prefix)) {
                        return unexpected("?", at);
                    }
                    self.node(at)?;
                    self.bump();
                    e = Expr::Try(Box::new(e), at);
                }
                // A call of the value of the expression (calls right after a name are read by parse_primary)
                Some('(') => {
                    let at = self.here();
                    self.node(at)?;
                    self.nest_in(at)?;
                    self.bump();
                    let args = self.parse_call_args();
                    self.nest -= 1;
                    let mut args = args?;
                    self.block_arg_after(String::new(), &mut args)?;
                    e = Expr::CallValue(Box::new(e), args, at);
                }
                _ => return Ok(e),
            }
        }
    }

    fn wait_follows(&self) -> bool {
        crate::syntax::parser::foreign::wait_place(self.rest()).is_some()
    }

    /// Reads the place after `join` or `recv` (`word`, at `pos`, just read): `join h` is `h.join()`.
    #[inline(never)]
    pub(crate) fn prefix_wait(&mut self, word: String, pos: Pos) -> PResult<Expr> {
        self.skip_ws()?;
        self.node(pos)?;
        let (name, p) = self.ident()?.expect("識別子の始まりを確かめた");
        let e = self.place_after(Expr::Name(name, p))?;
        if let Some(c @ ('.' | '(')) = self.peek() {
            return unexpected(&c.to_string(), self.here());
        }
        Ok(Expr::Method(
            Box::new(e),
            word,
            Vec::new(),
            pos,
            Sep::Prefix,
        ))
    }

    /// Reads the fields and indices after the head `e` of a place (`.name`, `.0`, `[index]`).
    pub(crate) fn place_after(&mut self, mut e: Expr) -> PResult<Expr> {
        loop {
            let at = self.here();
            match self.peek() {
                Some('.') if self.rest()[1..].starts_with(|c: char| c.is_ascii_digit()) => {
                    self.bump();
                    let (index, ipos) = self.tuple_index()?;
                    self.node(at)?;
                    e = Expr::Field(Box::new(e), index, ipos, Sep::Dot);
                }
                Some('.') if self.at_dot_ident() => {
                    self.bump();
                    let (member, mpos) = self.ident()?.expect("識別子の始まりを確かめた");
                    self.node(at)?;
                    e = Expr::Field(Box::new(e), member, mpos, Sep::Dot);
                }
                Some('[') => {
                    self.node(at)?;
                    self.nest_in(at)?;
                    self.bump();
                    let saved = core::mem::replace(&mut self.no_struct, false);
                    let idx = self.parse_expr();
                    self.no_struct = saved;
                    self.nest -= 1;
                    let idx = idx?;
                    self.expect_char(']')?;
                    e = Expr::Index(Box::new(e), Box::new(idx), at);
                }
                _ => return Ok(e),
            }
        }
    }

    /// Reads what follows `await` (at `pos`, just read) of another language, which the compiler reports.
    #[cold]
    #[inline(never)]
    fn await_expr(&mut self, pos: Pos) -> PResult<Expr> {
        self.skip_ws()?;
        self.node(pos)?;
        self.nest_in(pos)?;
        let operand = self.parse_word().and_then(|e| self.parse_postfix(e));
        self.nest -= 1;
        let awaited = |e| Box::new(Expr::Field(e, "await".to_string(), pos, Sep::Prefix));
        Ok(match operand? {
            Expr::Try(e, at) => Expr::Try(awaited(e), at),
            e => *awaited(Box::new(e)),
        })
    }

    /// Reads the number of a tuple element after `.` (`0`, or digits that do not start with `0`).
    pub(crate) fn tuple_index(&mut self) -> PResult<(String, Pos)> {
        let pos = self.here();
        let digits: String = self
            .rest()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if digits.len() > 1 && digits.starts_with('0') {
            return unexpected(&digits, pos);
        }
        self.pos += digits.len();
        Ok((digits, pos))
    }

    /// Whether `::` followed by the start of an identifier comes next.
    pub(crate) fn at_path_sep(&self) -> bool {
        self.rest().starts_with("::") && self.rest()[2..].chars().next().is_some_and(is_ident_start)
    }

    /// Reads `&mut` (with spaces allowed in between) if it comes next, returning the position of `&`.
    /// `&` not followed by `mut` (and not `&&`): where it is, after reading it.
    pub(crate) fn amp_prefix(&mut self) -> PResult<Option<Pos>> {
        self.skip_ws()?;
        if self.peek() != Some('&') || self.rest().starts_with("&&") {
            return Ok(None);
        }
        let start = self.pos;
        if self.mut_ref_prefix()?.is_some() {
            self.pos = start;
            return Ok(None);
        }
        let at = self.here();
        self.bump();
        Ok(Some(at))
    }

    pub(crate) fn mut_ref_prefix(&mut self) -> PResult<Option<Pos>> {
        self.skip_ws()?;
        let start = self.pos;
        if self.peek() != Some('&') || self.rest().starts_with("&&") {
            return Ok(None);
        }
        let at = self.here();
        self.bump();
        self.skip_ws()?;
        match self.ident()? {
            Some((w, _)) if w == "mut" => Ok(Some(at)),
            _ => {
                self.pos = start;
                Ok(None)
            }
        }
    }

    /// Whether `.` followed by the start of an identifier comes next.
    pub(crate) fn at_dot_ident(&self) -> bool {
        self.peek() == Some('.') && self.rest()[1..].chars().next().is_some_and(is_ident_start)
    }

    /// Reads `::name` as long as they continue, appending them to `path`.
    pub(crate) fn path_tail(&mut self, path: &mut String) -> PResult<()> {
        while self.at_path_sep() {
            self.pos += 2;
            let (seg, _) = self.ident()?.expect("識別子の始まりを確かめた");
            path.push_str("::");
            path.push_str(&seg);
        }
        Ok(())
    }

    /// Fails with `legacy_path_dot` when `.name` follows a path that can only continue with `::` (types, commands, labels,
    /// patterns). `path` is what has been read; `pos` is its start.
    pub(crate) fn reject_dot_path(&mut self, path: &str, pos: Pos) -> PResult<()> {
        if !self.at_dot_ident() {
            return Ok(());
        }
        let mut written = path.to_string();
        while self.at_dot_ident() || self.at_path_sep() {
            let sep = if self.peek() == Some('.') { "." } else { "::" };
            self.pos += sep.len();
            let (seg, _) = self.ident()?.expect("識別子の始まりを確かめた");
            written.push_str(sep);
            written.push_str(&seg);
        }
        legacy_dot(&written, pos)
    }

    /// A versioned name (`v2::game::hp`) can only be written in the `migrations` module (`spec/language/14-migrate.md`).
    /// When `name` starts one outside it, reads the whole name and fails with `schema_name_outside_migrations`.
    pub(crate) fn reject_versioned_name(&mut self, name: &str, pos: Pos) -> PResult<()> {
        if self.schema_names || !is_version_name(name) || !self.rest().starts_with("::") {
            return Ok(());
        }
        let mut full = name.to_string();
        while self.rest().starts_with("::")
            && self.rest()[2..].chars().next().is_some_and(is_ident_start)
        {
            self.pos += 2;
            let (seg, _) = self.ident()?.expect("識別子の始まりを確かめた");
            full.push_str("::");
            full.push_str(&seg);
        }
        err(
            DiagCode::SchemaNameOutsideMigrations,
            vec![("name", DiagArg::Str(full))],
            pos,
        )
    }

    /// After `(`: a parenthesized expression, or a tuple when a `,` follows the first expression (`(a, b)`, `(a,)`).
    fn parse_paren_or_tuple(&mut self, pos: Pos) -> PResult<Expr> {
        if self.eat(")")? {
            return Ok(Expr::Tuple(Vec::new(), pos));
        }
        let first = self.parse_expr()?;
        if !self.eat(",")? {
            self.expect_char(')')?;
            return Ok(first);
        }
        let mut items = vec![first];
        while !self.eat(")")? {
            items.push(self.parse_expr()?);
            if !self.eat(",")? {
                self.expect_char(')')?;
                break;
            }
        }
        Ok(Expr::Tuple(items, pos))
    }

    fn parse_primary(&mut self) -> PResult<Expr> {
        self.skip_ws()?;
        let pos = self.here();
        if first_word(self.rest()) == "let" {
            return err(DiagCode::InvalidLetCondition, vec![], pos);
        }
        match self.peek() {
            None => unexpected_eol(pos),
            Some('(') => self.paren_expr(pos),
            Some('[') => self.list_expr(pos),
            Some('"') => self.parse_string(),
            Some('.') if self.rest().starts_with("..") => open_range_error(pos),
            Some('\'')
                if crate::syntax::parser::char_literal_end(self.line.text, self.pos).is_some() =>
            {
                let (c, p) = self.parse_char_literal()?;
                Ok(Expr::Char(c, p))
            }
            Some('\'') if long_char_literal(&self.line.text[self.pos..]).is_some() => {
                long_char_error(&self.line.text[self.pos..], pos)
            }
            // A loop label before a `loop` expression (`'search: loop {`) or a block (`'a: {`)
            Some('\'') => self.labeled_loop_expr(pos),
            Some('{' | BLOCK_MARK) => self.block_expr(),
            Some('|') => self.lambda_expr(pos),
            // An `@` in the middle of an expression (`invalid_command_use` at compilation)
            Some('@') => self.misplaced_command(pos),
            Some(c) if c.is_ascii_digit() => self.parse_number(),
            Some('r') if self.raw_string_follows() => self.parse_raw_string(),
            Some(c) if is_ident_start(c) => self.parse_word(),
            Some(c) => unexpected(&c.to_string(), pos),
        }
    }

    /// A word at the start of an operand: a keyword expression, a literal word, a call, a path, a struct literal or a
    /// name.
    #[inline(never)]
    fn parse_word(&mut self) -> PResult<Expr> {
        let (name, p) = self.ident()?.expect("識別子の始まりを確かめた");
        self.reject_versioned_name(&name, p)?;
        // A raw identifier is never a keyword
        let key = if self.raw_ident { "" } else { name.as_str() };
        match key {
            "true" => Ok(Expr::Bool(true, p)),
            "false" => Ok(Expr::Bool(false, p)),
            // `call` can only be written as the initial value of `let`, the right-hand side of `=`, or a statement
            "call" | "spawn" => label_call_in_expression(key, p),
            "None" => Ok(Expr::None(p)),
            // `map` is a literal only before `{` (elsewhere it is a name)
            "map" if self.rest().trim_start_matches([' ', '\t']).starts_with('{') => {
                self.map_expr(p)
            }
            "Some" => self.some_expr(p),
            _ if self.rust_only_follows(key) => self.rust_only_expr(key, p),
            "join" | "recv" if self.wait_follows() => self.prefix_wait(name, p),
            "await" if crate::syntax::parser::foreign::awaits(self.rest()) => self.await_expr(p),
            _ if self.foreign_follows(key) => self.foreign_expr(key, p),
            "if" => self.parse_if_expr(p),
            "match" => self.parse_match_expr(p),
            "loop" => self.parse_loop_expr(p, None),
            // `self` is the first parameter of a method (a variable)
            n if is_reserved(n) && n != "self" && n != "Self" => unexpected(n, p),
            _ if self.at_path_sep() || self.at_turbofish() => self.parse_path_expr(name, p),
            // The old form `module.Type { … }` of a struct literal
            _ if !self.no_struct && self.at_dot_ident() && self.dotted_struct_literal_follows() => {
                let mut written = name.clone();
                self.bump();
                let (member, _) = self.ident()?.expect("識別子の始まりを確かめた");
                written.push('.');
                written.push_str(&member);
                legacy_dot(&written, p)
            }
            _ if self.peek() == Some('(') => self.call_expr(name, p),
            _ => {
                let tr = TypeRef {
                    module: None,
                    name: name.clone(),
                    pos: p,
                };
                if let Some(e) = self.try_struct_literal(tr, p)? {
                    return Ok(e);
                }
                Ok(Expr::Name(name, p))
            }
        }
    }

    // The operands that contain expressions are read in their own functions so that `parse_primary`, which is on the
    // stack once per nesting level, keeps a small frame.

    #[inline(never)]
    fn paren_expr(&mut self, pos: Pos) -> PResult<Expr> {
        self.node(pos)?;
        self.nest_in(pos)?;
        self.bump();
        let saved = core::mem::replace(&mut self.no_struct, false);
        let e = self.parse_paren_or_tuple(pos);
        self.no_struct = saved;
        self.nest -= 1;
        e
    }

    #[inline(never)]
    fn list_expr(&mut self, pos: Pos) -> PResult<Expr> {
        self.node(pos)?;
        self.nest_in(pos)?;
        self.bump();
        let saved = core::mem::replace(&mut self.no_struct, false);
        let items = self.parse_list_items();
        self.no_struct = saved;
        self.nest -= 1;
        Ok(Expr::List(items?, pos))
    }

    #[inline(never)]
    fn lambda_expr(&mut self, pos: Pos) -> PResult<Expr> {
        self.node(pos)?;
        self.nest_in(pos)?;
        let l = self.parse_lambda(pos);
        self.nest -= 1;
        Ok(Expr::Lambda(l?))
    }

    #[inline(never)]
    fn misplaced_command(&mut self, pos: Pos) -> PResult<Expr> {
        self.node(pos)?;
        self.nest_in(pos)?;
        let call = self.parse_command_call(true);
        self.nest -= 1;
        Ok(Expr::MisplacedCommand(Box::new(call?)))
    }

    /// `map { … }` (after the word `map`).
    #[inline(never)]
    fn map_expr(&mut self, p: Pos) -> PResult<Expr> {
        self.node(p)?;
        self.skip_ws()?;
        self.nest_in(p)?;
        self.bump();
        let saved = core::mem::replace(&mut self.no_struct, false);
        let entries = self.parse_map_entries();
        self.no_struct = saved;
        self.nest -= 1;
        Ok(Expr::Map(entries?, p))
    }

    /// `Some(expr)` (after the word `Some`).
    #[inline(never)]
    fn some_expr(&mut self, p: Pos) -> PResult<Expr> {
        self.node(p)?;
        if self.peek() != Some('(') {
            return unexpected_char(self.peek(), self.here());
        }
        self.nest_in(p)?;
        self.bump();
        let saved = core::mem::replace(&mut self.no_struct, false);
        let inner = self.parse_expr();
        self.no_struct = saved;
        self.nest -= 1;
        let inner = inner?;
        self.skip_ws()?;
        // A `,` can end it, as after the last argument of a call
        if self.peek() == Some(',') {
            self.bump();
        }
        self.expect_char(')')?;
        Ok(Expr::Some(Box::new(inner), p))
    }

    /// A call `name(args…)` (at the `(`).
    #[inline(never)]
    fn call_expr(&mut self, name: String, p: Pos) -> PResult<Expr> {
        self.node(p)?;
        self.nest_in(p)?;
        self.bump();
        let args = self.parse_call_args_spanned();
        self.nest -= 1;
        let (mut args, spans) = args?;
        self.block_arg_after(name.clone(), &mut args)?;
        Ok(Expr::Call(name, args, p, Box::new(spans)))
    }

    /// Reads the rest of a path `name::member…` after its first name: `module::name` (a variable, constant, `fn`, label
    /// or type of a module, or a host variable), `package::name(…)` (a query command), `Type::Variant`, and with a third
    /// name `module::Type::Variant` or `module::Trait::method(…)` (a member of a type). In `migrations`, the whole path
    /// but the last name is the module (`v2::story::ch1::seen`).
    fn parse_path_expr(&mut self, first: String, p: Pos) -> PResult<Expr> {
        self.node(p)?;
        let mut segs = vec![first];
        // The type arguments after each word (`::<…>`), by the index of the word
        let mut tfs = Vec::new();
        let mut end = self.pos;
        loop {
            if self.at_turbofish() {
                tfs.push((segs.len() - 1, self.type_args()?));
            }
            if !self.at_path_sep() {
                break;
            }
            self.pos += 2;
            segs.push(self.ident()?.expect("識別子の始まりを確かめた").0);
            end = self.pos;
        }
        if tfs.is_empty() {
            return self.path_words(segs, end, p);
        }
        if segs.len() == 1 {
            let (_, a) = tfs.pop().expect("型引数を読んだ");
            let name = segs.pop().expect("1 つの語");
            return self.turbofish_word(name, p, a);
        }
        let words = segs.len();
        let e = self.path_words(segs, end, p)?;
        self.path_type_args(e, words, tfs)
    }

    /// The expression of a path of two words or more (`segs`; `end` is where the last word ends).
    fn path_words(&mut self, mut segs: Vec<String>, end: usize, p: Pos) -> PResult<Expr> {
        let (name, member, rest) = if self.schema_names {
            let member = segs.pop().expect("2 つ以上の名前");
            (segs.join("::"), member, Vec::new())
        } else {
            let rest = segs.split_off(2);
            let member = segs.pop().expect("2 つ以上の名前");
            (segs.pop().expect("2 つ以上の名前"), member, rest)
        };
        if rest.is_empty() && self.peek() == Some('(') {
            self.nest_in(p)?;
            self.bump();
            let args = self.parse_call_args_spanned();
            self.nest -= 1;
            let (mut args, spans) = args?;
            self.block_arg_after(format!("{name}::{member}"), &mut args)?;
            return Ok(Expr::QueryCall(name, member, args, p, Box::new(spans)));
        }
        let mpos = self.line.pos(end - rest.last().unwrap_or(&member).len());
        {
            // `story::ch1::Item { … }`: the words before the last are the module (a path through modules)
            let (module, last) = match rest.split_last() {
                None => (name.clone(), &member),
                Some((last, between)) => {
                    let mut m = format!("{name}::{member}");
                    for w in between {
                        m.push_str("::");
                        m.push_str(w);
                    }
                    (m, last)
                }
            };
            let tr = TypeRef {
                module: Some((module, p)),
                name: last.clone(),
                pos: mpos,
            };
            if let Some(e) = self.try_struct_literal(tr, p)? {
                return Ok(e);
            }
        }
        let mut e = Expr::Qualified(name, member, p);
        let last = rest.len();
        for (i, seg) in rest.into_iter().enumerate() {
            if i + 1 == last && self.peek() == Some('(') {
                self.nest_in(mpos)?;
                self.bump();
                let args = self.parse_call_args();
                self.nest -= 1;
                let mut args = args?;
                self.block_arg_after(seg.clone(), &mut args)?;
                return Ok(Expr::Method(Box::new(e), seg, args, mpos, Sep::Path));
            }
            e = Expr::Field(Box::new(e), seg, mpos, Sep::Path);
        }
        Ok(e)
    }

    /// After a name, whether `.name { fields }` follows (the old form of a struct literal of another module's type). The
    /// contents of the braces decide it, not the case of the name, as type names need not start with an upper-case
    /// letter.
    fn dotted_struct_literal_follows(&self) -> bool {
        let r = &self.rest()[1..];
        let len = r.find(|c: char| !is_ident_continue(c)).unwrap_or(r.len());
        let brace = r[len..].trim_start_matches([' ', '\t']);
        brace.starts_with('{') && !literal::brace_is_block(brace)
    }

    /// Reads a lambda `|param, ...| expr` (`|| expr` has no parameters). The body is as long an expression as continues.
    #[inline(never)]
    fn parse_lambda(&mut self, pos: Pos) -> PResult<Box<Lambda>> {
        let mut params = Vec::new();
        if !self.eat("||")? {
            self.bump();
            self.skip_ws()?;
            if self.peek() == Some('|') {
                self.bump();
            } else {
                loop {
                    self.skip_ws()?;
                    let mutable = self.eat_mut()?;
                    self.skip_ws()?;
                    let (name, npos, pat) = if mutable.is_none() && self.peek() == Some('(') {
                        let p = self.parse_bind_pattern()?;
                        let n = params.len();
                        (format!("$tuple{n}"), p.pos(), Some(p))
                    } else {
                        let (name, npos) = self.expect_name()?;
                        (name, npos, None)
                    };
                    let ty = if self.eat(":")? {
                        if let Some(at) = self.mut_ref_prefix()? {
                            let inner = self.parse_type_name()?;
                            Some(TyName {
                                name: ty::MUT_REF_TYPE.to_string(),
                                args: vec![inner],
                                pos: at,
                            })
                        } else {
                            Some(self.parse_type_name()?)
                        }
                    } else {
                        None
                    };
                    params.push(LambdaParam {
                        name,
                        pos: npos,
                        mutable,
                        ty,
                        pat,
                    });
                    self.skip_ws()?;
                    match self.peek() {
                        Some(',') => {
                            self.bump();
                        }
                        Some('|') => {
                            self.bump();
                            break;
                        }
                        c => return unexpected_char(c, self.here()),
                    }
                }
            }
        }
        let ret = self.lambda_ret()?;
        let mut body = match self.lambda_block()? {
            Some(b) => b,
            None if ret.is_some() => return unexpected_char(self.peek(), self.here()),
            None => {
                let saved = core::mem::replace(&mut self.no_struct, false);
                let body = self.parse_expr();
                self.no_struct = saved;
                body?
            }
        };
        // A tuple pattern parameter binds its names by a `match` on the hidden parameter around the body
        for p in params.iter().rev() {
            let Some(pat) = &p.pat else { continue };
            let bpos = body.pos();
            body = Expr::Match(Box::new(crate::syntax::ast::MatchExpr {
                scrutinee: Expr::Name(p.name.clone(), p.pos),
                arms: vec![crate::syntax::ast::ExprArm {
                    pattern: pat.clone(),
                    guard: None,
                    body: crate::syntax::ast::ValueBlock {
                        stmts: Vec::new(),
                        value: Some(body),
                        pos: bpos,
                        src: crate::syntax::ast::Src::default(),
                    },
                    pos: p.pos,
                }],
                pos: p.pos,
                src: crate::syntax::ast::Src::default(),
            }));
        }
        Ok(Box::new(Lambda {
            params,
            ret,
            body,
            pos,
        }))
    }

    /// After the parameters of a lambda, the return type written as `-> T`.
    #[inline(never)]
    fn lambda_ret(&mut self) -> PResult<Option<Box<crate::syntax::ast::TyName>>> {
        let save = self.pos;
        self.skip_ws()?;
        if !self.eat("->")? {
            self.pos = save;
            return Ok(None);
        }
        self.skip_ws()?;
        Ok(Some(Box::new(self.parse_type_name()?)))
    }
}

impl ExprParser<'_> {
    /// The block body of a lambda (`|x| { … }`, on this line or read line by line), as a block argument compiled as a value
    /// block. `None` if the body is not a block.
    fn lambda_block(&mut self) -> PResult<Option<Expr>> {
        let save = self.pos;
        self.skip_ws()?;
        let mut b = if self.peek() == Some(BLOCK_MARK)
            && let Some(VBlock::Arg(b)) = self.line.block_at(self.pos)
        {
            let b = b.clone();
            self.bump();
            b
        } else if self.peek() == Some('{') {
            let pos = self.here();
            self.node(pos)?;
            self.nest_in(pos)?;
            self.bump();
            let r = self.inline_block_arg(pos, LAMBDA_CALLEE.to_string());
            self.nest -= 1;
            r?
        } else {
            self.pos = save;
            return Ok(None);
        };
        if let Some((_, p)) = b.params.first() {
            return unexpected("=>", *p);
        }
        b.callee = LAMBDA_CALLEE.to_string();
        b.value = true;
        Ok(Some(Expr::Block(Box::new(b))))
    }

    /// A block expression `{ stmt… expr }` (kept off the recursive path).
    #[inline(never)]
    fn block_expr(&mut self) -> PResult<Expr> {
        let pos = self.here();
        match self.lambda_block()? {
            Some(Expr::Block(mut b)) => {
                b.callee = BLOCK_CALLEE.to_string();
                Ok(Expr::Block(b))
            }
            _ => unexpected_char(self.peek(), pos),
        }
    }
}

/// The callee of a block expression in diagnostics.
pub(crate) const BLOCK_CALLEE: &str = "{…}";

/// The callee of a lambda's block body in diagnostics.
pub(crate) const LAMBDA_CALLEE: &str = "|…|";

/// The text between the quotes of a `char` literal with more than one `char` (`'ab'`) at the start of `rest`. A loop
/// label (`'outer: loop`) has no closing quote right after its name and gives `None`.
#[inline(never)]
fn long_char_literal(rest: &str) -> Option<&str> {
    let body = rest.strip_prefix('\'')?;
    let end = body.find('\'')?;
    let text = &body[..end];
    let label_like = text.chars().all(|c| c == '_' || c.is_alphanumeric())
        && body[end + 1..].trim_start().starts_with(':');
    let n = text.chars().count();
    ((2..=16).contains(&n)
        && !text.contains(char::is_whitespace)
        && !text.contains('\\')
        && !label_like)
        .then_some(text)
}

/// `char_literal_too_long` for the literal at the start of `rest` (kept off the recursive path).
#[inline(never)]
fn long_char_error<T>(rest: &str, pos: Pos) -> PResult<T> {
    let text = long_char_literal(rest).unwrap_or_default();
    err(
        DiagCode::CharLiteralTooLong,
        vec![("text", DiagArg::Str(text.to_string()))],
        pos,
    )
}

/// A range without a start where ranges without an end cannot be written (kept off the recursive path).
#[inline(never)]
fn open_range_error<T>(pos: Pos) -> PResult<T> {
    err(DiagCode::OpenRangeNotAllowed, vec![], pos)
}

/// `call` or `spawn` in the middle of an expression (kept out of the expression reader, whose frame is on the stack once
/// per nesting level).
#[cold]
#[inline(never)]
fn label_call_in_expression<T>(keyword: &str, p: Pos) -> PResult<T> {
    let code = if keyword == "spawn" {
        DiagCode::SpawnInExpression
    } else {
        DiagCode::CallInExpression
    };
    err(code, vec![], p)
}

impl ExprParser<'_> {
    /// Whether `word` (just read) starts a form only Rust has: a macro (`vec![…]`) or an `unsafe` block.
    #[inline(never)]
    fn rust_only_follows(&self, word: &str) -> bool {
        let rest = self.rest();
        (word == "unsafe"
            && rest
                .trim_start_matches([' ', '\t'])
                .starts_with(['{', BLOCK_MARK]))
            || crate::syntax::parser::rust_only::macro_name(word, rest).is_some()
    }

    /// Whether `word` (just read) starts a form of another language (`await h`, `not a`).
    #[inline(never)]
    fn foreign_follows(&self, word: &str) -> bool {
        crate::syntax::parser::foreign::at_operand(word, self.rest()).is_some()
    }

    /// Reports the form [`Self::foreign_follows`] found.
    #[cold]
    #[inline(never)]
    fn foreign_expr(&self, word: &str, pos: Pos) -> PResult<Expr> {
        let found = crate::syntax::parser::foreign::at_operand(word, self.rest());
        Err(crate::syntax::parser::foreign::report(
            found.expect("foreign_follows が見つけた"),
            pos,
        ))
    }

    /// Reports the form [`Self::rust_only_follows`] found.
    #[cold]
    #[inline(never)]
    fn rust_only_expr(&self, word: &str, pos: Pos) -> PResult<Expr> {
        match crate::syntax::parser::rust_only::macro_name(word, self.rest()) {
            Some(m) => rust_only(crate::syntax::parser::rust_only::macro_kind(&m), &m, pos),
            None => rust_only("unsafe", word, pos),
        }
    }
}

/// Before the name of a method that starts a line, while the formatter reads a statement (`.__yd12__map(…)` for the
/// `.map(…)` of line 12).
pub(crate) const CHAIN_MARK: &str = "__yd";

/// A method's name without the formatter's [`CHAIN_MARK`].
fn chained_name(name: &str) -> &str {
    name.strip_prefix(CHAIN_MARK)
        .and_then(|r| r.split_once("__"))
        .map_or(name, |(_, n)| n)
}
