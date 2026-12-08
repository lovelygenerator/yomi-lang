//! Line parsing: classifies lines and builds the syntax tree.

pub(crate) mod text;

pub(crate) use text::*;

use std::collections::{HashMap, HashSet};

use super::ast::{
    AssignOp, ChoiceOpt, ConstDecl, Expr, FieldBind, IdentRef, IdentityDecl, ImplDecl, Import,
    InterpLoc, LabelCall, LabelDecl, LabelRef, MatchArm, MethodAst, Module, Param, PathElem,
    Pattern, Pos, STATEMENT_METHODS, StableId, Stmt, StrPart, SugarLine, SugarLineKind, TextLoc,
    TraitDecl, TyName, TypeDeclAst, TypeDeclKind, TypeParamAst, VarDecl, VariantAst,
};
use super::expr::{
    BLOCK_MARK, ExprParser, Line, PErr, PResult, Seg, VBlock, err, first_word, is_ident_continue,
    is_ident_start, unexpected, unexpected_char, unexpected_eol,
};
use super::keywords::{is_block_statement, is_declaration, is_reserved, starts_block};
use crate::diag::{DiagArg, DiagCode, Diagnostic, Severity};
use crate::value::Constraint;

pub(crate) mod block;
mod branch;
pub(crate) mod continuation;
pub(crate) mod decl;
mod let_stmt;
pub(crate) mod script;
pub(crate) use decl::infix_prefix as decl_infix_prefix;
pub(crate) use decl::is_const_decl as decl_is_const;
pub(crate) use decl::private_prefix as decl_private_prefix;
pub(crate) mod schema;

/// Module name → the identity names declared by that module. Used to classify lines (whether `name「` is a quote line).
pub(crate) type IdentMap = HashMap<String, HashSet<String>>;

/// If `IdentMap` has this key, all names are treated as identities (so that REPL's `completeness` can judge multi-line
/// quote lines as incomplete without knowing the environment; section 7.5.1 of `spec/host/07-repl/`). It is never a
/// module name.
pub(crate) const ANY_IDENTITY: &str = "*";

/// Picks up the paths of `use`d modules (or packages) (`story::ch1`) from the `use` lines of the source (a
/// preliminary scan, like `scan_identities`; `{ }` is expanded and `as` aliases are skipped; the correctness of the syntax
/// is checked by the real parse).
pub(crate) fn scan_imports(source: &str) -> Vec<String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut out = Vec::new();
    for l in source.split('\n') {
        let t = l.trim_start_matches([' ', '\t']);
        if let Some(rest) = t.strip_prefix("use").or_else(|| t.strip_prefix("import"))
            && rest.starts_with([' ', '\t', '{'])
        {
            scan_import_tree(rest, &mut Vec::new(), &mut out, 0);
        }
    }
    out
}

/// The body of `scan_imports`. Returns the rest after reading (`None` if it cannot be read).
fn scan_import_tree<'a>(
    s: &'a str,
    prefix: &mut Vec<String>,
    out: &mut Vec<String>,
    depth: usize,
) -> Option<&'a str> {
    const WS: [char; 2] = [' ', '\t'];
    if depth > 16 {
        return None;
    }
    let s = s.trim_start_matches(WS);
    if let Some(mut r) = s.strip_prefix('{') {
        loop {
            r = scan_import_tree(r, prefix, out, depth + 1)?.trim_start_matches(WS);
            match r.strip_prefix(',') {
                Some(n) => {
                    let n = n.trim_start_matches(WS);
                    if let Some(end) = n.strip_prefix('}') {
                        return Some(end);
                    }
                    r = n;
                }
                None => return r.strip_prefix('}'),
            }
        }
    }
    let base = prefix.len();
    let mut cur = s;
    let result = loop {
        let w = first_word(cur);
        if w.is_empty() {
            break None;
        }
        prefix.push(crate::base::ident::normalize_name(w));
        cur = cur[w.len()..].trim_start_matches(WS);
        if let Some(r) = cur.strip_prefix("::") {
            let r = r.trim_start_matches(WS);
            if r.starts_with('{') {
                break scan_import_tree(r, prefix, out, depth + 1);
            }
            cur = r;
            continue;
        }
        out.push(prefix.join("::"));
        break Some(match cur.strip_prefix("as") {
            Some(a) if !a.starts_with(is_ident_continue) => {
                let a = a.trim_start_matches(WS);
                &a[first_word(a).len()..]
            }
            _ => cur,
        });
    };
    prefix.truncate(base);
    result
}

/// Picks up declared identity names from `identity name = ...` in the source (a preliminary scan for classifying lines;
/// the correctness of the syntax is checked by the real parse).
pub(crate) fn scan_identities(source: &str) -> HashSet<String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut out = HashSet::new();
    for l in source.split('\n') {
        let t = l.trim_start_matches([' ', '\t']);
        let t = &t[decl::private_prefix(t).unwrap_or(0)..];
        if let Some(rest) = t.strip_prefix("identity")
            && rest.starts_with([' ', '\t'])
        {
            let name = first_word(rest.trim_start_matches([' ', '\t']));
            if !name.is_empty() {
                out.insert(crate::base::ident::normalize_name(name));
            }
        }
    }
    out
}

/// Parses the source of a module (knowing only that module's identities).
#[cfg(test)]
pub(crate) fn parse(source: &str, module: &str) -> (Module, Vec<Diagnostic>) {
    let mut idents = IdentMap::new();
    idents.insert(module.to_string(), scan_identities(source));
    parse_with(source, module, &idents)
}

/// Parses the source of a module. Diagnostics are returned in the order found (reads line by line so errors do not
/// cascade). `idents` are the identities of all modules (used to classify lines).
pub(crate) fn parse_with(
    source: &str,
    module: &str,
    idents: &IdentMap,
) -> (Module, Vec<Diagnostic>) {
    let mut p = Parser::new(source, module, idents);
    p.parse_module();
    (p.out, p.diags)
}

/// Parses a sequence of statements of REPL input (the same grammar as a label body; a top-level `}` is
/// `unexpected_close`). Diagnostics are in the order found (same as `parse_with`).
pub(crate) fn parse_repl_body(
    source: &str,
    module: &str,
    idents: &IdentMap,
) -> (Vec<Stmt>, Vec<Diagnostic>) {
    let mut p = Parser::new(source, module, idents);
    let mut body = Vec::new();
    while p.i < p.lines.len() {
        let raw = p.lines[p.i];
        let no = p.i as u32 + 1;
        p.i += 1;
        let off = indent_len(raw);
        let t = &raw[off..];
        if t.is_empty() || t.starts_with("//") {
            continue;
        }
        if t.starts_with('}') {
            let e = PErr {
                code: DiagCode::UnexpectedClose,
                args: Vec::new(),
                pos: Line::new(raw, no).pos(off),
            };
            p.push(e);
            continue;
        }
        let joined = match p.join_statement(raw, no, off, off) {
            Ok(j) => j,
            Err(e) => {
                p.push(e);
                continue;
            }
        };
        let last = p.lines[p.i - 1];
        let line = match &joined {
            Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            None => Line::new(raw, no),
        };
        match p.parse_stmt(&line, off) {
            Ok(Some(st)) => body.push(st),
            Ok(None) => {}
            Err(e) => {
                if starts_block(first_word(t)) && opens_block(last) {
                    p.skip_block();
                }
                p.push(e);
            }
        }
    }
    (body, p.diags)
}

/// Checks whether one line of REPL input can be read as a single expression (③ of section 7.2.1 of
/// `spec/host/07-repl/`). If not, returns the diagnostics.
pub(crate) fn parse_expr_line(text: &str, module: &str, line_no: u32) -> Result<Expr, Diagnostic> {
    let line = Line::new(text, line_no);
    let mut ep = ExprParser::new(&line, 0);
    let res = (|| {
        let e = ep.parse_expr()?;
        ep.expect_end()?;
        Ok(e)
    })();
    res.map_err(|e: PErr| Diagnostic {
        module: module.to_string(),
        line: e.pos.line,
        col: e.pos.col,
        severity: Severity::Error,
        code: e.code,
        args: e.args,
    })
}

/// The form of the body of an option.
pub(crate) enum OptionBody {
    /// A multi-line block (the position of `{`).
    Block(Pos),
    /// A one-line block (the byte position right after `{`, and the position of `{`).
    Inline(usize, Pos),
    /// One statement (the starting byte position).
    Stmt(usize),
}

/// Decides the form of the body of an option (the non-recursive part; keeps the frame off the recursive path).
#[inline(never)]
pub(crate) fn classify_option_body(jl: &Line<'_>, body_at: usize) -> PResult<OptionBody> {
    let mut ep = ExprParser::new(jl, body_at);
    if ep.peek() == Some('{') {
        let open = ep.here();
        ep.bump();
        let after = ep.pos;
        Ok(if ep.at_end()? {
            OptionBody::Block(open)
        } else {
            OptionBody::Inline(after, open)
        })
    } else if ep.at_end()? {
        unexpected_eol(ep.here())
    } else {
        Ok(OptionBody::Stmt(ep.pos))
    }
}

/// The head of an `if` / `else if`: a condition, or `let pattern = expr`.
enum Head {
    Cond(Expr),
    Let(Pattern, Expr),
    Chain(Vec<crate::syntax::ast::CondTerm>),
}

/// The kind of continuation after `}` (the body has not been read yet).
enum TailKind {
    /// No continuation (or an error was recorded and reading stopped).
    End,
    /// `else {` (the position of `else`, and the byte position after `{` for a one-line block).
    Else(Pos, Option<usize>),
    /// `else if cond {` (the condition, the position of `if`, and the byte position after `{` for a one-line block).
    ElseIf(Head, Pos, Option<usize>),
}

/// Where a body ended: at a `}` line (if any), or in the middle of the header's line (the byte position after `}`).
enum After<'a> {
    Close(Option<Close<'a>>),
    Inline(usize),
}

struct Close<'a> {
    raw: &'a str,
    no: u32,
    /// The byte position right after `}`.
    off: usize,
}

/// The state of line-by-line parsing.
pub(crate) struct Parser<'a> {
    pub(crate) module: &'a str,
    /// The DSL that reads the lines the core grammar does not read (only the script DSL exists).
    pub(crate) dsl: &'static dyn Dsl,
    pub(crate) idents: &'a IdentMap,
    pub(crate) lines: Vec<&'a str>,
    pub(crate) i: usize,
    pub(crate) diags: Vec<Diagnostic>,
    pub(crate) out: Module,
    /// The nesting depth of the block being read.
    pub(crate) depth: u32,
    /// Stopped reading because the nesting was too deep.
    pub(crate) aborted: bool,
    /// Whether a declaration other than `use` has already been read (`use`s are written before other declarations).
    pub(crate) seen_decl: bool,
    /// The position of `infix` on the declaration line being read (taken by the `fn` it marks).
    pub(crate) infix_at: Option<Pos>,
    /// How many block arguments the lines being read are inside (their lines that are not statements are expressions).
    pub(crate) block_args: u32,
}

/// A DSL (`spec/dsl/`): reads, into the core syntax tree, the lines that the core grammar does not classify (④〜⑥ of
/// section 2.1 of `spec/language/02-lines.md`) and the text of options written in `「」`.
pub(crate) trait Dsl {
    /// The DSL name (`name.<dsl>.yomi`).
    fn name(&self) -> &'static str;
    /// Reads a line that is not a core line.
    fn line(&self, p: &mut Parser<'_>, line: &Line<'_>, off: usize) -> PResult<Stmt>;
    /// Reads the text of an option that starts with `「` at `off`: the line joined up to the matching `」`, and the body.
    fn option_text(
        &self,
        p: &mut Parser<'_>,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<(Joined, Vec<StrPart>)>;
    /// The standard form (`yomi fmt`) of a one-line DSL line. `written` is the line as written, from its first character.
    fn canonical(&self, line: &SugarLine, written: &str) -> String;
}

impl<'a> Parser<'a> {
    /// Splits into lines, removing the leading BOM and trailing `\r`.
    pub(crate) fn new(source: &'a str, module: &'a str, idents: &'a IdentMap) -> Self {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        Parser {
            module,
            dsl: &script::Script,
            idents,
            lines: source
                .split('\n')
                .map(|l| l.strip_suffix('\r').unwrap_or(l))
                .collect(),
            i: 0,
            diags: Vec::new(),
            out: Module::default(),
            depth: 0,
            aborted: false,
            seen_decl: false,
            infix_at: None,
            block_args: 0,
        }
    }
}

/// The maximum nesting of blocks (`label`, `if`, `else`, `while`, `choice`).
const MAX_BLOCK_DEPTH: u32 = 64;

/// The number of bytes of leading whitespace (spaces and tabs).
pub(crate) fn indent_len(raw: &str) -> usize {
    raw.len() - raw.trim_start_matches([' ', '\t']).len()
}

/// Removes a comment in the middle of a line (`//` outside string literals).
pub(crate) fn strip_comment(s: &str) -> &str {
    let mut in_str = false;
    let mut esc = false;
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            return &s[..i];
        }
        i += 1;
    }
    s
}

/// Whether the line ends with `{` (opens a block).
fn opens_block(s: &str) -> bool {
    strip_comment(s).trim_end().ends_with('{')
}

/// An assignment operator at the start of the line (`=`, `+=`, and so on) and the number of bytes up to its end.
fn assign_op_at(rest: &str) -> Option<(AssignOp, usize)> {
    let r = rest.trim_start_matches([' ', '\t']);
    let skipped = rest.len() - r.len();
    let table: [(&str, AssignOp); 11] = [
        ("<<=", AssignOp::Shl),
        (">>=", AssignOp::Shr),
        ("&=", AssignOp::BitAnd),
        ("|=", AssignOp::BitOr),
        ("^=", AssignOp::BitXor),
        ("+=", AssignOp::Add),
        ("-=", AssignOp::Sub),
        ("*=", AssignOp::Mul),
        ("/=", AssignOp::Div),
        ("%=", AssignOp::Rem),
        ("=", AssignOp::Set),
    ];
    for (s, op) in table {
        if r.starts_with(s) {
            if op == AssignOp::Set && (r.starts_with("==") || r.starts_with("=>")) {
                return None;
            }
            return Some((op, skipped + s.len()));
        }
    }
    None
}

impl<'a> Parser<'a> {
    /// Collects syntax errors as diagnostics.
    fn push(&mut self, e: PErr) {
        self.diags.push(Diagnostic {
            module: self.module.to_string(),
            line: e.pos.line,
            col: e.pos.col,
            severity: Severity::Error,
            code: e.code,
            args: e.args,
        });
    }

    /// Whether the name is a usable identity (this module's or an `use`d module's).
    fn is_identity(&self, name: &str) -> bool {
        if self.idents.contains_key(ANY_IDENTITY) {
            return true;
        }
        let has = |m: &str| self.idents.get(m).is_some_and(|s| s.contains(name));
        has(self.module) || self.out.imports.iter().any(|i| has(&i.path))
    }

    /// Whether `module.name` is a declared identity.
    fn is_qualified_identity(&self, module: &str, name: &str) -> bool {
        self.idents.contains_key(ANY_IDENTITY)
            || self.idents.get(module).is_some_and(|s| s.contains(name))
    }
}

/// If the line starts with `target = expr`, `target += expr` or `target.push(expr)`, reads that statement. The target is
/// a variable followed by `.field` and `[index]` (also `module::variable`). If the form does not match, `None` (read as a
/// plain line or the like). Errors after the assignment symbol or the `(` of an updating method has been read are
/// errors.
fn parse_target_stmt(line: &Line<'_>, off: usize, word: &str, pos: Pos) -> PResult<Option<Stmt>> {
    let t = &line.text[off..];
    let after = &t[word.len()..];
    // If the word at the start of the line is not immediately followed by `.`, `[` or an assignment symbol, it is not a
    // statement with a target
    if !(after.starts_with('.')
        || after.starts_with("::")
        || after.starts_with('[')
        || assign_op_at(after).is_some())
    {
        return Ok(None);
    }
    let mut ep = ExprParser::new(line, off + word.len());
    let mut module: Option<(String, Pos)> = None;
    let word_nfc = crate::base::ident::normalize_name(word);
    let mut name = word_nfc.clone();
    let mut path: Vec<PathElem> = Vec::new();
    if ep.at_path_sep() {
        // `module::variable`
        ep.pos += 2;
        let Some((member, _)) = ep.ident().ok().flatten() else {
            return Ok(None);
        };
        if ep.at_path_sep() {
            return Ok(None);
        }
        module = Some((std::mem::replace(&mut name, member), pos));
    }
    loop {
        match ep.peek() {
            Some('.') if after_dot_is_ident(&ep) => {
                ep.bump();
                let Some((member, mpos)) = ep.ident().ok().flatten() else {
                    return Ok(None);
                };
                if ep.peek() == Some('(') {
                    if !STATEMENT_METHODS.contains(&member.as_str()) {
                        return Ok(None);
                    }
                    if module.is_none() && path.is_empty() && is_reserved(&name) {
                        return Ok(None);
                    }
                    ep.bump();
                    let args = ep.parse_call_args()?;
                    ep.expect_end()?;
                    return Ok(Some(Stmt::ListMethod {
                        module,
                        name,
                        path,
                        method: member,
                        method_pos: mpos,
                        args,
                        pos,
                    }));
                }
                path.push(PathElem::Field(member, mpos));
            }
            Some('.') if ep.rest()[1..].starts_with(|c: char| c.is_ascii_digit()) => {
                ep.bump();
                let (index, ipos) = ep.tuple_index()?;
                path.push(PathElem::Field(index, ipos));
            }
            Some('[') => {
                let at = ep.here();
                ep.bump();
                let Ok(idx) = ep.parse_expr() else {
                    return Ok(None);
                };
                if ep.expect_char(']').is_err() {
                    return Ok(None);
                }
                path.push(PathElem::Index(idx, at));
            }
            _ => break,
        }
    }
    let Some((op, len)) = assign_op_at(ep.rest()) else {
        return Ok(None);
    };
    ep.pos += len;
    let value = if op == AssignOp::Set {
        parse_value(&mut ep)?
    } else {
        ep.parse_expr()?
    };
    ep.expect_end()?;
    Ok(Some(Stmt::Assign {
        module,
        name,
        path,
        op,
        value,
        pos,
    }))
}

/// Whether what follows the current `.` starts an identifier.
fn after_dot_is_ident(ep: &ExprParser<'_>) -> bool {
    ep.rest()[1..].chars().next().is_some_and(is_ident_start)
}

/// The difference between `{` and `}` outside strings (positive if there are more `{`).
pub(crate) fn brace_balance(s: &str) -> i32 {
    let mut d = 0;
    let mut in_str = false;
    let mut esc = false;
    for c in s.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => d += 1,
            '}' => d -= 1,
            _ => {}
        }
    }
    d
}

/// Reads the fields `name: type, ...` of a `struct` up to the closing `}` (the `{` has been read).
pub(crate) fn parse_fields(ep: &mut ExprParser<'_>) -> PResult<Vec<(String, Pos, TyName)>> {
    let mut fields = Vec::new();
    ep.skip_ws()?;
    if ep.peek() == Some('}') {
        ep.bump();
        return Ok(fields);
    }
    loop {
        let (name, pos) = ep.expect_field_name()?;
        ep.expect_char(':')?;
        let ty = ep.parse_type_name()?;
        fields.push((name, pos, ty));
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
            ep.skip_ws()?;
            if ep.peek() == Some('}') {
                break;
            }
        } else {
            break;
        }
    }
    ep.expect_char('}')?;
    Ok(fields)
}

/// Reads the variants `name`, `name(type, ...)` of an `enum` up to the closing `}` (the `{` has been read).
pub(crate) fn parse_variants(ep: &mut ExprParser<'_>) -> PResult<Vec<VariantAst>> {
    let mut variants = Vec::new();
    loop {
        let (name, pos) = ep.expect_name()?;
        let mut args = Vec::new();
        ep.skip_ws()?;
        if ep.peek() == Some('(') {
            ep.bump();
            loop {
                args.push(ep.parse_type_name()?);
                ep.skip_ws()?;
                if ep.peek() == Some(',') {
                    ep.bump();
                } else {
                    break;
                }
            }
            ep.expect_char(')')?;
        }
        variants.push(VariantAst { name, pos, args });
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
            ep.skip_ws()?;
            if ep.peek() == Some('}') {
                break;
            }
        } else {
            break;
        }
    }
    ep.expect_char('}')?;
    Ok(variants)
}

/// Reads `pattern [if cond] =>` of an arm. Returns the pattern, the condition and the starting byte position of the body.
/// Not on the recursive path.
#[inline(never)]
pub(crate) fn parse_arm_head(
    line: &Line<'_>,
    off: usize,
) -> PResult<(super::ast::Pattern, Option<Expr>, usize)> {
    let mut ep = ExprParser::new(line, off);
    let pattern = ep.parse_pattern()?;
    ep.skip_ws()?;
    let guard = if first_word(ep.rest()) == "if" {
        ep.pos += 2;
        Some(ep.parse_expr()?)
    } else {
        None
    };
    ep.skip_ws()?;
    if ep.rest().starts_with("=>") {
        ep.pos += 2;
    } else if ep.rest().is_empty() {
        return unexpected_eol(ep.here());
    } else {
        return unexpected(&ep.found_here(), ep.here());
    }
    ep.skip_ws()?;
    Ok((pattern, guard, ep.pos))
}

/// The initial value of `let` or the right-hand side of `=`. An expression, a label call with `call`, or a command call
/// with `@` (receives the return value; can have a stable ID).
pub(crate) fn parse_value(ep: &mut ExprParser<'_>) -> PResult<Expr> {
    ep.skip_ws()?;
    if ep.peek() == Some('@') {
        let mut call = ep.parse_command_call()?;
        call.id = read_stable_id(ep)?;
        return Ok(Expr::Command(call));
    }
    if first_word(ep.rest()) == "call" {
        let pos = ep.here();
        ep.pos += "call".len();
        return Ok(Expr::LabelCall(parse_label_call(ep, pos)?));
    }
    ep.parse_expr()
}

/// Reads a label name (`label` or `module::label`).
fn parse_label_ref(ep: &mut ExprParser<'_>) -> PResult<LabelRef> {
    let (first, first_pos) = ep.expect_name()?;
    ep.reject_dot_path(&first, first_pos)?;
    if ep.at_path_sep() {
        ep.pos += 2;
        let (name, _) = ep.expect_name()?;
        ep.reject_dot_path(&format!("{first}::{name}"), first_pos)?;
        return Ok(LabelRef {
            module: Some((first, first_pos)),
            name,
        });
    }
    Ok(LabelRef {
        module: None,
        name: first,
    })
}

/// Reads `label(expr, ...)` after `call` (`call` has been read). `pos` is the position of `call`.
fn parse_label_call(ep: &mut ExprParser<'_>, pos: Pos) -> PResult<LabelCall> {
    let target = parse_label_ref(ep)?;
    ep.expect_char('(')?;
    let args = ep.parse_call_args()?;
    Ok(LabelCall {
        target,
        args,
        pos,
        block: label_block_head(ep)?,
    })
}

/// After the `)` of a label call: `{` (with `name, … =>`) ending the line opens the block of the call, whose lines the
/// parser reads afterwards ([`Parser::read_label_blocks`]).
fn label_block_head(
    ep: &mut ExprParser<'_>,
) -> PResult<Option<Box<crate::syntax::ast::LabelBlock>>> {
    let save = ep.pos;
    ep.skip_ws()?;
    if ep.peek() != Some('{') {
        ep.pos = save;
        return Ok(None);
    }
    let pos = ep.here();
    ep.bump();
    let params = ep.block_params()?;
    Ok(Some(Box::new(crate::syntax::ast::LabelBlock {
        params,
        body: Vec::new(),
        pos,
        src: crate::syntax::ast::Src::default(),
    })))
}

/// Reads a type name.
pub(crate) fn parse_type(ep: &mut ExprParser<'_>) -> PResult<TyName> {
    ep.parse_type_name()
}

/// Reads the parameters `name: type [= default], ...` of a label or `fn` up to the closing `)` (the `(` has been read).
pub(crate) fn parse_params(ep: &mut ExprParser<'_>) -> PResult<Vec<Param>> {
    let mut params = Vec::new();
    ep.skip_ws()?;
    if ep.peek() == Some(')') {
        ep.bump();
        return Ok(params);
    }
    loop {
        let (name, pos) = ep.expect_name()?;
        ep.expect_char(':')?;
        let mut_ref = ep.mut_ref_prefix()?;
        let ty = parse_type(ep)?;
        ep.skip_ws()?;
        let default = if ep.peek() == Some('=') {
            ep.bump();
            Some(ep.parse_expr()?)
        } else {
            None
        };
        params.push(Param {
            name,
            pos,
            mut_ref,
            ty,
            default,
        });
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
        } else {
            break;
        }
    }
    ep.expect_char(')')?;
    Ok(params)
}
