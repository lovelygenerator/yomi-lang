//! Parsing expressions (reads through one line by character position).

use std::borrow::Cow;

use super::ast::{
    BinOp, CallSpans, CommandCall, Expr, FieldInit, InterpLoc, Lambda, LambdaParam, Pattern, Pos,
    Sep, StrPart, TextLoc, TyName, TypeRef, UnOp,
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
mod ty;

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
    let mut end = 0;
    for (i, c) in s.char_indices() {
        let ok = if i == 0 {
            is_ident_start(c)
        } else {
            is_ident_continue(c)
        };
        if !ok {
            break;
        }
        end = i + c.len_utf8();
    }
    &s[..end]
}

/// The expression parser.
pub(crate) struct ExprParser<'a> {
    pub line: &'a Line<'a>,
    pub pos: usize,
    /// The remaining number of expression nodes that can be made (so deep nesting and long chains do not exhaust the stack).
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
}

/// The maximum number of nodes in one expression (the inside of `${}` is counted separately).
pub(crate) const MAX_EXPR_NODES: u32 = 200;

/// The maximum nesting of parentheses and unary operators.
const MAX_EXPR_NEST: u32 = 24;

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

    /// Counts one expression node. `TooDeep` if there are too many.
    fn node(&mut self, pos: Pos) -> PResult<()> {
        if self.budget == 0 {
            return err(
                DiagCode::TooDeep,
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
                Ok(Some((
                    crate::base::ident::normalize_name(&self.line.text[start..self.pos]),
                    self.line.pos(start),
                )))
            }
            _ => Ok(None),
        }
    }

    /// Requires an identifier. Reserved words and the built-in names that make values (`Some`, `None`, `Ok`, `Err`) are
    /// not allowed.
    pub fn expect_name(&mut self) -> PResult<(String, Pos)> {
        match self.ident()? {
            Some((n, p)) if super::keywords::is_builtin_value_name(&n) => {
                err(DiagCode::BuiltinName, vec![("name", DiagArg::Str(n))], p)
            }
            Some((n, p)) if !is_reserved(&n) => Ok((n, p)),
            Some((n, p)) => unexpected(&n, p),
            None => unexpected_char(self.peek(), self.here()),
        }
    }

    /// A field name: any identifier, reserved words included.
    pub fn expect_field_name(&mut self) -> PResult<(String, Pos)> {
        match self.ident()? {
            Some((n, p)) => Ok((n, p)),
            None => unexpected_char(self.peek(), self.here()),
        }
    }

    pub fn parse_expr(&mut self) -> PResult<Expr> {
        self.parse_or()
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
        let mut left = self.parse_and()?;
        loop {
            let pos = {
                self.skip_ws()?;
                self.here()
            };
            if self.eat("||")? {
                let right = self.parse_and()?;
                self.node(pos)?;
                left = Expr::Binary(BinOp::Or, Box::new(left), Box::new(right), pos);
            } else {
                return Ok(left);
            }
        }
    }

    fn parse_and(&mut self) -> PResult<Expr> {
        let mut left = self.parse_eq()?;
        loop {
            let pos = {
                self.skip_ws()?;
                self.here()
            };
            if self.eat("&&")? {
                let right = self.parse_eq()?;
                self.node(pos)?;
                left = Expr::Binary(BinOp::And, Box::new(left), Box::new(right), pos);
            } else {
                return Ok(left);
            }
        }
    }

    /// An expression without `&&` and `||` outside parentheses (a term of a condition).
    pub(crate) fn parse_eq_level(&mut self) -> PResult<Expr> {
        self.parse_eq()
    }

    fn parse_eq(&mut self) -> PResult<Expr> {
        let left = self.parse_cmp()?;
        self.skip_ws()?;
        let pos = self.here();
        let op = if self.eat("==")? {
            BinOp::Eq
        } else if self.eat("!=")? {
            BinOp::Ne
        } else {
            return Ok(left);
        };
        let right = self.parse_cmp()?;
        self.skip_ws()?;
        if self.rest().starts_with("==") || self.rest().starts_with("!=") {
            return unexpected(&self.rest()[..2], self.here());
        }
        self.node(pos)?;
        Ok(Expr::Binary(op, Box::new(left), Box::new(right), pos))
    }

    /// Infix calls `left name right` (between `+` `-` and the comparisons; left associative).
    fn parse_infix(&mut self) -> PResult<Expr> {
        let mut left = self.parse_bit_or()?;
        loop {
            let back = self.pos;
            let Some((name, pos)) = self.ident()? else {
                self.pos = back;
                return Ok(left);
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
                return Ok(left);
            }
            let right = self.parse_bit_or()?;
            self.node(pos)?;
            left = Expr::Infix(name, Box::new(left), Box::new(right), pos);
        }
    }

    fn parse_cmp(&mut self) -> PResult<Expr> {
        let left = self.parse_infix()?;
        self.skip_ws()?;
        let pos = self.here();
        let op = if self.eat("<=")? {
            BinOp::Le
        } else if self.eat(">=")? {
            BinOp::Ge
        } else if self.eat_not_followed("<", &['=', '<'])? {
            BinOp::Lt
        } else if self.eat_not_followed(">", &['=', '>'])? {
            BinOp::Gt
        } else {
            return Ok(left);
        };
        let right = self.parse_infix()?;
        self.skip_ws()?;
        let r = self.rest();
        if (r.starts_with('<') && !r.starts_with("<<"))
            || (r.starts_with('>') && !r.starts_with(">>"))
        {
            let n = if r[1..].starts_with('=') { 2 } else { 1 };
            return unexpected(&r[..n], self.here());
        }
        self.node(pos)?;
        Ok(Expr::Binary(op, Box::new(left), Box::new(right), pos))
    }

    /// The bit operators `|` `^` `&` `<<` `>>` (binding tighter in that order; all left-associative), read by precedence
    /// climbing so that an operand without them costs one frame.
    fn parse_bit_or(&mut self) -> PResult<Expr> {
        self.parse_bits(1)
    }

    fn parse_bits(&mut self, min: u8) -> PResult<Expr> {
        let mut left = self.parse_add()?;
        loop {
            self.skip_ws()?;
            let pos = self.here();
            let r = self.rest();
            let next = |i: usize| r[i..].chars().next();
            let (op, len, level) = if r.starts_with("<<") && next(2) != Some('=') {
                (BinOp::Shl, 2, 4)
            } else if r.starts_with(">>") && next(2) != Some('=') {
                (BinOp::Shr, 2, 4)
            } else if r.starts_with('&') && !matches!(next(1), Some('&' | '=')) {
                (BinOp::BitAnd, 1, 3)
            } else if r.starts_with('^') && next(1) != Some('=') {
                (BinOp::BitXor, 1, 2)
            } else if r.starts_with('|') && !matches!(next(1), Some('|' | '=')) {
                (BinOp::BitOr, 1, 1)
            } else {
                return Ok(left);
            };
            if level < min {
                return Ok(left);
            }
            self.pos += len;
            self.nest_in(pos)?;
            let right = self.parse_bits(level + 1);
            self.nest -= 1;
            let right = right?;
            self.node(pos)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right), pos);
        }
    }

    fn parse_add(&mut self) -> PResult<Expr> {
        let mut left = self.parse_mul()?;
        loop {
            self.skip_ws()?;
            let pos = self.here();
            let op = if self.eat_not_followed("+", &['='])? {
                BinOp::Add
            } else if self.eat_not_followed("-", &['=', '>'])? {
                BinOp::Sub
            } else {
                return Ok(left);
            };
            let right = self.parse_mul()?;
            self.node(pos)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right), pos);
        }
    }

    fn parse_mul(&mut self) -> PResult<Expr> {
        let mut left = self.parse_unary()?;
        loop {
            self.skip_ws()?;
            let pos = self.here();
            let op = if self.eat_not_followed("*", &['='])? {
                BinOp::Mul
            } else if self.eat_not_followed("/", &['=', '/'])? {
                BinOp::Div
            } else if self.eat_not_followed("%", &['='])? {
                BinOp::Rem
            } else {
                return Ok(left);
            };
            let right = self.parse_unary()?;
            self.node(pos)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right), pos);
        }
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        self.skip_ws()?;
        let pos = self.here();
        if self.eat_not_followed("-", &['=', '>'])? {
            self.node(pos)?;
            self.nest_in(pos)?;
            let e = self.parse_unary();
            self.nest -= 1;
            let e = e?;
            return Ok(Expr::Unary(UnOp::Neg, Box::new(e), pos));
        }
        if self.eat_not_followed("+", &['='])? {
            self.node(pos)?;
            self.nest_in(pos)?;
            let e = self.parse_unary();
            self.nest -= 1;
            let e = e?;
            return Ok(Expr::Unary(UnOp::Pos, Box::new(e), pos));
        }
        if self.eat_not_followed("!", &['='])? {
            self.node(pos)?;
            self.nest_in(pos)?;
            let e = self.parse_unary();
            self.nest -= 1;
            let e = e?;
            return Ok(Expr::Unary(UnOp::Not, Box::new(e), pos));
        }
        let e = self.parse_primary()?;
        self.parse_postfix(e)
    }

    /// Reads postfix `.name`, `.name(expr, ...)` and `[expr]` as long as they continue.
    fn parse_postfix(&mut self, mut e: Expr) -> PResult<Expr> {
        loop {
            match self.peek() {
                // A number literal followed by `.digits` (`1.5.2`) is not an element of a tuple
                Some('.')
                    if matches!(e, Expr::Int(..) | Expr::Float(..))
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
                    if self.peek() == Some('(') {
                        self.nest_in(mpos)?;
                        self.bump();
                        let args = self.parse_call_args();
                        self.nest -= 1;
                        let mut args = args?;
                        self.block_arg_after(member.clone(), &mut args)?;
                        e = Expr::Method(Box::new(e), member, args, mpos, Sep::Dot);
                    } else {
                        e = Expr::Field(Box::new(e), member, mpos, Sep::Dot);
                    }
                }
                Some('[') => {
                    let at = self.here();
                    self.node(at)?;
                    self.nest_in(at)?;
                    self.bump();
                    let saved = std::mem::replace(&mut self.no_struct, false);
                    let idx = self.parse_expr();
                    self.no_struct = saved;
                    self.nest -= 1;
                    let idx = idx?;
                    self.expect_char(']')?;
                    e = Expr::Index(Box::new(e), Box::new(idx), at);
                }
                Some('?') => {
                    let at = self.here();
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

    /// A versioned name (`v2::game::hp`) can only be written in the `migrations` module (`spec/language/07-migrate.md`).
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
            Some('(') => {
                self.node(pos)?;
                self.nest_in(pos)?;
                self.bump();
                let saved = std::mem::replace(&mut self.no_struct, false);
                let e = self.parse_paren_or_tuple(pos);
                self.no_struct = saved;
                self.nest -= 1;
                e
            }
            Some('[') => {
                self.node(pos)?;
                self.nest_in(pos)?;
                self.bump();
                let saved = std::mem::replace(&mut self.no_struct, false);
                let items = self.parse_list_items();
                self.no_struct = saved;
                self.nest -= 1;
                Ok(Expr::List(items?, pos))
            }
            Some('"') => self.parse_string(),
            Some('|') => {
                self.node(pos)?;
                self.nest_in(pos)?;
                let l = self.parse_lambda(pos);
                self.nest -= 1;
                Ok(Expr::Lambda(Box::new(l?)))
            }
            // An `@` in the middle of an expression (`invalid_command_use` at compilation)
            Some('@') => {
                self.node(pos)?;
                self.nest_in(pos)?;
                let call = self.parse_command_call();
                self.nest -= 1;
                Ok(Expr::MisplacedCommand(call?))
            }
            Some(c) if c.is_ascii_digit() => self.parse_number(),
            Some(c) if is_ident_start(c) => {
                let (name, p) = self.ident()?.expect("識別子の始まりを確かめた");
                self.reject_versioned_name(&name, p)?;
                match name.as_str() {
                    "true" => Ok(Expr::Bool(true, p)),
                    "false" => Ok(Expr::Bool(false, p)),
                    // `call` can only be written as the initial value of `let`, the right-hand side of `=`, or a statement
                    "call" => err(DiagCode::CallInExpression, vec![], p),
                    "None" => Ok(Expr::None(p)),
                    // `map` is a literal only before `{` (elsewhere it is a name)
                    "map" if self.rest().trim_start_matches([' ', '\t']).starts_with('{') => {
                        self.node(p)?;
                        self.skip_ws()?;
                        self.nest_in(p)?;
                        self.bump();
                        let saved = std::mem::replace(&mut self.no_struct, false);
                        let entries = self.parse_map_entries();
                        self.no_struct = saved;
                        self.nest -= 1;
                        Ok(Expr::Map(entries?, p))
                    }
                    "Some" => {
                        self.node(p)?;
                        if self.peek() != Some('(') {
                            return unexpected_char(self.peek(), self.here());
                        }
                        self.nest_in(p)?;
                        self.bump();
                        let saved = std::mem::replace(&mut self.no_struct, false);
                        let inner = self.parse_expr();
                        self.no_struct = saved;
                        self.nest -= 1;
                        let inner = inner?;
                        self.expect_char(')')?;
                        Ok(Expr::Some(Box::new(inner), p))
                    }
                    "if" => self.parse_if_expr(p),
                    "match" => self.parse_match_expr(p),
                    // `self` is the first parameter of a method (a variable)
                    n if is_reserved(n) && n != "self" => unexpected(n, p),
                    _ if self.at_path_sep() => self.parse_path_expr(name, p),
                    // The old form `module.Type { … }` of a struct literal
                    _ if !self.no_struct
                        && self.at_dot_ident()
                        && self.dotted_struct_literal_follows() =>
                    {
                        let mut written = name.clone();
                        self.bump();
                        let (member, _) = self.ident()?.expect("識別子の始まりを確かめた");
                        written.push('.');
                        written.push_str(&member);
                        legacy_dot(&written, p)
                    }
                    _ if self.peek() == Some('(') => {
                        self.node(p)?;
                        self.nest_in(p)?;
                        self.bump();
                        let args = self.parse_call_args();
                        self.nest -= 1;
                        let mut args = args?;
                        self.block_arg_after(name.clone(), &mut args)?;
                        Ok(Expr::Call(name, args, p))
                    }
                    _ => {
                        let tr = TypeRef {
                            module: None,
                            name: name.clone(),
                            pos: p,
                        };
                        if let Some(lit) = self.try_struct_literal(tr, p)? {
                            return Ok(lit);
                        }
                        Ok(Expr::Name(name, p))
                    }
                }
            }
            Some(c) => unexpected(&c.to_string(), pos),
        }
    }

    /// Reads the rest of a path `name::member…` after its first name: `module::name` (a variable, constant, `fn`, label
    /// or type of a module, or a host variable), `package::name(…)` (a query command), `Type::Variant`, and with a third
    /// name `module::Type::Variant` or `module::Trait::method(…)` (a member of a type). In `migrations`, the whole path
    /// but the last name is the module (`v2::story::ch1::seen`).
    fn parse_path_expr(&mut self, first: String, p: Pos) -> PResult<Expr> {
        self.node(p)?;
        let mut segs = vec![first];
        while self.at_path_sep() {
            self.pos += 2;
            segs.push(self.ident()?.expect("識別子の始まりを確かめた").0);
        }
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
        let mpos = self
            .line
            .pos(self.pos - rest.last().unwrap_or(&member).len());
        if rest.is_empty() {
            let tr = TypeRef {
                module: Some((name.clone(), p)),
                name: member.clone(),
                pos: mpos,
            };
            if let Some(lit) = self.try_struct_literal(tr, p)? {
                return Ok(lit);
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

    /// After a name, whether `.Name {` follows (the old form of a struct literal of another module's type).
    fn dotted_struct_literal_follows(&self) -> bool {
        let r = &self.rest()[1..];
        let len = r.find(|c: char| !is_ident_continue(c)).unwrap_or(r.len());
        r[..len].chars().next().is_some_and(char::is_uppercase)
            && r[len..].trim_start_matches([' ', '\t']).starts_with('{')
    }

    /// Reads a lambda `|param, ...| expr` (`|| expr` has no parameters). The body is as long an expression as continues.
    fn parse_lambda(&mut self, pos: Pos) -> PResult<Lambda> {
        let mut params = Vec::new();
        if !self.eat("||")? {
            self.bump();
            self.skip_ws()?;
            if self.peek() == Some('|') {
                self.bump();
            } else {
                loop {
                    self.skip_ws()?;
                    let (name, npos, pat) = if self.peek() == Some('(') {
                        let p = self.parse_bind_pattern()?;
                        let n = params.len();
                        (format!("$tuple{n}"), p.pos(), Some(p))
                    } else {
                        let (name, npos) = self.expect_name()?;
                        (name, npos, None)
                    };
                    let ty = if self.eat(":")? {
                        if let Some(at) = self.mut_ref_prefix()? {
                            return err(
                                DiagCode::InvalidMutRef,
                                vec![("what", DiagArg::Str("lambda".to_string()))],
                                at,
                            );
                        }
                        Some(self.parse_type_name()?)
                    } else {
                        None
                    };
                    params.push(LambdaParam {
                        name,
                        pos: npos,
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
        let saved = std::mem::replace(&mut self.no_struct, false);
        let body = self.parse_expr();
        self.no_struct = saved;
        let mut body = body?;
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
                        value: body,
                        pos: bpos,
                        src: crate::syntax::ast::Src::default(),
                    },
                    pos: p.pos,
                }],
                pos: p.pos,
                src: crate::syntax::ast::Src::default(),
            }));
        }
        Ok(Lambda { params, body, pos })
    }
}
