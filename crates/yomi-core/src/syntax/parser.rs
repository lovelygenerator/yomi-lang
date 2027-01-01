//! Line parsing: classifies lines and builds the syntax tree.

use crate::prelude::*;

pub(crate) mod text;

pub(crate) use text::*;

use crate::base::hash::{HashMap, HashSet};

use super::ast::{
    AssignOp, ChoiceOpt, ConstDecl, Expr, FieldBind, IdentRef, IdentityDecl, ImplDecl, Import,
    InherentFnAst, InherentImplDecl, InterpLoc, LabelCall, LabelDecl, LabelRef, MatchArm,
    MethodAst, Module, Param, PathElem, Pattern, Pos, STATEMENT_METHODS, StableId, Stmt, StrPart,
    SugarLine, SugarLineKind, TextLoc, TraitDecl, TyName, TypeDeclAst, TypeDeclKind, TypeParamAst,
    VarDecl, VariantAst, VisScope,
};
use super::expr::{
    BLOCK_MARK, ExprParser, Line, PErr, PResult, Seg, VBlock, err, first_word, is_ident_continue,
    is_ident_start, rust_only, unexpected, unexpected_char, unexpected_eol,
};
use super::keywords::{is_block_statement, is_declaration, is_reserved, starts_block};
use crate::diag::{DiagArg, DiagCode, Diagnostic, Severity};
use crate::value::Constraint;

pub(crate) mod attrs;
pub(crate) mod block;
mod branch;
pub(crate) mod continuation;
pub(crate) mod decl;
pub(crate) mod embed;
pub(crate) mod foreign;
mod let_stmt;
pub(crate) mod rust_only;
pub(crate) mod script;
#[cfg(any(feature = "fmt", feature = "repl"))]
pub(crate) use decl::const_fn_prefix as decl_const_fn_prefix;
#[cfg(any(feature = "fmt", feature = "repl"))]
pub(crate) use decl::infix_prefix as decl_infix_prefix;
#[cfg(any(feature = "fmt", feature = "repl"))]
pub(crate) use decl::is_const_decl as decl_is_const;
#[cfg(feature = "repl")]
pub(crate) use decl::private_prefix as decl_private_prefix;
#[cfg(any(feature = "fmt", feature = "repl"))]
pub(crate) use decl::pub_vis as decl_pub_vis;
#[cfg(any(feature = "fmt", feature = "dev"))]
pub(crate) use decl::read_vis as decl_read_vis;
pub(crate) mod schema;

mod arms;
mod fields;
mod imports;
mod label_call;
pub(crate) use arms::*;
pub(crate) use fields::*;
pub(crate) use imports::*;
pub(crate) use label_call::*;

/// Module name → the identity names declared by that module. Used to classify lines (whether `name「` is a quote line).
pub(crate) type IdentMap = HashMap<String, HashSet<String>>;

/// If `IdentMap` has this key, all names are treated as identities (so that REPL's `completeness` can judge multi-line
/// quote lines as incomplete without knowing the environment; section 7.5.1 of `spec/host/07-repl/`). It is never a
/// module name.
pub(crate) const ANY_IDENTITY: &str = "*";

/// The key of [`IdentMap`] with the names of the packages (`CompileOptions::package`), whose modules read `crate::` as the
/// package. It is never a module name.
pub(crate) const CRATES: &str = "crate";

/// Parses the source of a module (knowing only that module's identities).
#[cfg(test)]
pub(crate) fn parse(source: &str, module: &str) -> (Module, Vec<Diagnostic>) {
    let mut idents = IdentMap::default();
    idents.insert(module.to_string(), scan_identities(source));
    parse_with(source, module, &idents)
}

/// Parses the source of a module. Diagnostics are returned in the order found (reads line by line so errors do not
/// cascade). `idents` are the identities of all modules (used to classify lines).
#[cfg(any(test, feature = "repl"))]
pub(crate) fn parse_with(
    source: &str,
    module: &str,
    idents: &IdentMap,
) -> (Module, Vec<Diagnostic>) {
    parse_with_kind(source, module, idents, false)
}

/// Like [`parse_with`]; `core` tells whether the module is a core language file (lines in the shape of a call are call
/// statements).
pub(crate) fn parse_with_kind(
    source: &str,
    module: &str,
    idents: &IdentMap,
    core: bool,
) -> (Module, Vec<Diagnostic>) {
    parse_lowered(source, module, idents, core, &[])
}

/// [`parse_with_kind`] for a source whose lines `lowered` replaced block embeddings in a dialect.
pub(crate) fn parse_lowered(
    source: &str,
    module: &str,
    idents: &IdentMap,
    core: bool,
    lowered: &[core::ops::Range<u32>],
) -> (Module, Vec<Diagnostic>) {
    let scan = embed::scan(source, core);
    let mut p = Parser::new(&scan.text, module, idents);
    p.core = core;
    p.lowered = lowered;
    p.parse_module();
    if let Some(pos) = scan.open {
        p.push(PErr {
            code: DiagCode::UnterminatedComment,
            args: vec![],
            pos,
        });
    }
    (p.out, p.diags)
}

/// Replaces the block comments (`/* … */`, which nest) of `source` with spaces, one for each character, keeping line ends
/// (so positions stay the same). In a core language file (`core`) a block comment starts at any `/*` outside a string
/// literal and a `//` comment; in a script DSL file only at a `/*` that starts a line (after its indentation), as a `//`
/// comment of a line of text does (`spec/language/01-lexical.md` 1.3). The second value is where an unclosed one starts,
/// and the third the numbers (1-based) of the lines that start inside one.
pub(crate) fn blank_block_comments(
    source: &str,
    core: bool,
) -> (alloc::borrow::Cow<'_, str>, Option<Pos>, Vec<u32>) {
    if !source.contains("/*") {
        return (alloc::borrow::Cow::Borrowed(source), None, Vec::new());
    }
    let mut inside = Vec::new();
    let b = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut depth = 0u32;
    let mut open = None;
    // Where the outermost block comment starts, in `source` and in `out`
    let mut open_at = (0, 0);
    let (mut line, mut col) = (1u32, 1u32);
    let mut in_str = false;
    let mut esc = false;
    let mut line_comment = false;
    let mut line_start = true;
    let mut raw_until = 0;
    let mut i = 0;
    while i < b.len() {
        let c = source[i..].chars().next().unwrap_or(' ');
        let n = c.len_utf8();
        if c == '\n' {
            out.push('\n');
            (line, col) = (line + 1, 1);
            if depth > 0 {
                inside.push(line);
            }
            // In a core language file a string literal can go on to the next line (`\` at the end of a line too)
            if !core {
                in_str = false;
            }
            esc = false;
            line_comment = false;
            line_start = true;
            i += 1;
            continue;
        }
        if depth > 0 {
            if source[i..].starts_with("/*") {
                depth += 1;
                out.push_str("  ");
                (i, col) = (i + 2, col + 2);
            } else if source[i..].starts_with("*/") {
                depth -= 1;
                out.push_str("  ");
                (i, col) = (i + 2, col + 2);
            } else {
                out.push(if c == '\r' { '\r' } else { ' ' });
                (i, col) = (i + n, col + 1);
            }
            continue;
        }
        // Inside a raw string literal (it can go on to later lines)
        if i < raw_until {
            out.push(c);
            (i, col) = (i + n, col + 1);
            continue;
        }
        let starts =
            source[i..].starts_with("/*") && !in_str && !line_comment && (core || line_start);
        if starts {
            depth = 1;
            open = Some(Pos { line, col });
            open_at = (i, out.len());
            out.push_str("  ");
            (i, col) = (i + 2, col + 2);
            continue;
        }
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
        } else if !line_comment && c == '"' {
            if let Some(end) = raw_string_end(source, i).filter(|_| core) {
                raw_until = end;
                out.push(c);
                (i, col) = (i + n, col + 1);
                line_start = false;
                continue;
            }
            in_str = core;
        } else if !line_comment
            && core
            && c == '\''
            && let Some(end) = char_literal_end(source, i)
        {
            // `'"'` and `'/'` are `char` literals, not the start of a string or a comment
            out.push_str(&source[i..end]);
            col += source[i..end].chars().count() as u32;
            i = end;
            line_start = false;
            continue;
        } else if source[i..].starts_with("//") {
            line_comment = true;
        }
        if c != ' ' && c != '\t' {
            line_start = false;
        }
        out.push(c);
        (i, col) = (i + n, col + 1);
    }
    if depth > 0
        && let Some(p) = open
        && let Some(nl) = source[open_at.0..].find('\n')
    {
        // An unclosed one is the rest of its line only, so that the lines after it are still read
        let cut = out[open_at.1..]
            .find('\n')
            .map_or(out.len(), |c| open_at.1 + c);
        out.truncate(cut);
        inside.retain(|&l| l <= p.line);
        let (rest, _, rest_inside) = blank_block_comments(&source[open_at.0 + nl..], core);
        out.push_str(&rest);
        inside.extend(rest_inside.into_iter().map(|l| l + p.line - 1));
    }
    (
        alloc::borrow::Cow::Owned(out),
        open.filter(|_| depth > 0),
        inside,
    )
}

#[cfg(feature = "repl")]
/// Parses a sequence of statements of REPL input (the same grammar as a label body; a top-level `}` is
/// `unexpected_close`). Diagnostics are in the order found (same as `parse_with`).
pub(crate) fn parse_repl_body(
    source: &str,
    module: &str,
    idents: &IdentMap,
) -> (Vec<Stmt>, Vec<Diagnostic>) {
    let (blanked, open, _) = blank_block_comments(source, false);
    let mut p = Parser::new(&blanked, module, idents);
    if let Some(pos) = open {
        p.push(PErr {
            code: DiagCode::UnterminatedComment,
            args: vec![],
            pos,
        });
    }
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

#[cfg(feature = "repl")]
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
    ElseIf(Box<Head>, Pos, Option<usize>),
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
    /// The `use`s read so far in the bodies being read, innermost last.
    pub(crate) body_uses: Vec<Import>,
    /// The nesting depth of the block being read.
    pub(crate) depth: u32,
    /// Stopped reading because the nesting was too deep.
    pub(crate) aborted: bool,
    /// An unclosed bracket ran to the end of the file, taking the closing `}` of the open blocks with it (their
    /// `unterminated_block` is not reported).
    pub(crate) bracket_at_eof: bool,
    /// Whether a declaration other than `use` has already been read (`use`s are written before other declarations).
    pub(crate) seen_decl: bool,
    /// The lines (1-based) that replaced the block embeddings in a dialect: the `use`s of each are only written before the
    /// other declarations of the same lines (`spec/language/03-items/08-embed.md` 3.8).
    pub(crate) lowered: &'a [core::ops::Range<u32>],
    /// The index in `lowered` of the lines being read, and whether a declaration was read before them.
    pub(crate) in_lowered: Option<(usize, bool)>,
    /// The position of `infix` on the declaration line being read (taken by the `fn` it marks).
    pub(crate) infix_at: Option<Pos>,
    /// Where `const` is, for the `const fn` being read.
    pub(crate) const_fn_at: Option<Pos>,
    /// How many block arguments the lines being read are inside (their lines that are not statements are expressions).
    pub(crate) block_args: u32,
    /// Whether the lines being read are in the body of a `fn` (a line that is not a statement is an expression, and the
    /// last line of a block may be its value).
    pub(crate) fn_body: bool,
    /// Whether the module is a core language file, where a line in the shape of a call is a call statement without `@`
    /// (`spec/language/02-lines.md` 2.1).
    pub(crate) core: bool,
    /// The name of the `fn` or `label` whose body is being read (`Type::method` for a method), which names the `fn`s
    /// declared in it.
    pub(crate) outer_name: String,
    /// Whether the `fn` about to be read is declared in a body.
    pub(crate) local_fn: bool,
    /// Whether the lines being read are the content of a `script { }` embedding.
    pub(crate) in_embed: bool,
    /// The attribute lines read since the last declaration (taken by the declaration that follows them).
    pub(crate) pending_attrs: Vec<attrs::PendingAttr>,
}

/// A DSL (`spec/dsl/`): reads, into the core syntax tree, the lines that the core grammar does not classify (④ of section
/// 2.1 of `spec/language/02-lines.md`; section 1.1 of `spec/dsl/script/01-lines.md`) and the text of options written in
/// `「」`.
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
    #[cfg_attr(
        not(feature = "fmt"),
        allow(dead_code, reason = "used only by the formatter")
    )]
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
            body_uses: Vec::new(),
            depth: 0,
            aborted: false,
            bracket_at_eof: false,
            seen_decl: false,
            lowered: &[],
            in_lowered: None,
            infix_at: None,
            const_fn_at: None,
            block_args: 0,
            fn_body: false,
            core: false,
            outer_name: String::new(),
            local_fn: false,
            in_embed: false,
            pending_attrs: Vec::new(),
        }
    }
}

/// The maximum nesting of blocks (`label`, `if`, `else`, `while`, `choice`).
const MAX_BLOCK_DEPTH: u32 = 64;

/// The number of bytes of leading whitespace (spaces and tabs).
pub(crate) fn indent_len(raw: &str) -> usize {
    raw.len() - raw.trim_start_matches([' ', '\t']).len()
}

/// If the `"` at byte `at` of `text` opens a raw string (`r"…"`, `r#"…"#`), the byte after its end (the end of `text` if
/// it is not closed).
pub(crate) fn raw_string_end(text: &str, at: usize) -> Option<usize> {
    let b = text.as_bytes();
    let hashes = b[..at].iter().rev().take_while(|&&c| c == b'#').count();
    let r = at.checked_sub(hashes + 1)?;
    if b[r] != b'r'
        || r > 0
            && (b[r - 1].is_ascii_alphanumeric()
                || matches!(b[r - 1], b'_' | b'#')
                || b[r - 1] >= 0x80)
    {
        return None;
    }
    let close = format!("\"{}", "#".repeat(hashes));
    Some(
        text[at + 1..]
            .find(&close)
            .map_or(text.len(), |e| at + 1 + e + close.len()),
    )
}

/// If the `'` at byte `at` of `text` opens a `char` literal (`'a'`, `'\n'`, `'\x41'`, `'\u{1F600}'`), the byte after its closing
/// `'`. A loop label (`'outer`) has no closing `'` and gives `None`.
pub(crate) fn char_literal_end(text: &str, at: usize) -> Option<usize> {
    let rest = text.get(at + 1..)?;
    let mut cs = rest.char_indices();
    let (_, c) = cs.next()?;
    let len = match c {
        '\\' => match cs.next()?.1 {
            'n' | 't' | 'r' | '0' | '\\' | '\'' | '"' | '$' => 2,
            'x' => 4,
            'u' => {
                let close = rest.get(2..)?.strip_prefix('{')?.find('}')?;
                3 + close + 1
            }
            _ => return None,
        },
        '\'' | '\n' => return None,
        c => c.len_utf8(),
    };
    (rest.as_bytes().get(len) == Some(&b'\'')).then_some(at + 1 + len + 1)
}

/// [`char_literal_end`] for text held as `char`s: the number of `char`s of the literal at `at` (quotes included).
#[cfg(any(feature = "dev", feature = "editor"))]
pub(crate) fn char_literal_len(chars: &[char], at: usize) -> Option<usize> {
    // The longest literal is `'\u{10FFFF}'`
    let tail: String = chars.get(at..)?.iter().take(12).collect();
    char_literal_end(&tail, 0).map(|e| tail[..e].chars().count())
}

/// Removes a comment in the middle of a line (`//` outside string literals).
pub(crate) fn strip_comment(s: &str) -> &str {
    if !s.as_bytes().contains(&b'/') {
        return s;
    }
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
            if let Some(end) = raw_string_end(s, i) {
                i = end;
                continue;
            }
            in_str = true;
        } else if c == b'\''
            && let Some(end) = char_literal_end(s, i)
        {
            i = end;
            continue;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            return &s[..i];
        }
        i += 1;
    }
    s
}

/// Whether the line ends with `{` (opens a block).
pub(crate) fn opens_block(s: &str) -> bool {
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
    fn push(&mut self, mut e: PErr) {
        if e.code == DiagCode::UnterminatedBlock && self.bracket_at_eof {
            return;
        }
        // A comment where more was expected: the line ended early (the comment is not a token)
        if e.code == DiagCode::UnexpectedToken
            && matches!(e.args.as_slice(), [(_, DiagArg::Str(f))] if f == "/")
            && self.comment_at(e.pos)
        {
            e.code = DiagCode::UnexpectedEol;
            e.args.clear();
        }
        self.diags.push(Diagnostic {
            module: self.module.to_string(),
            line: e.pos.line,
            col: e.pos.col,
            severity: Severity::Error,
            code: e.code,
            args: e.args,
        });
    }

    /// Whether a comment (`//`) starts at the position.
    fn comment_at(&self, pos: Pos) -> bool {
        let Some(l) = (pos.line as usize)
            .checked_sub(1)
            .and_then(|i| self.lines.get(i))
        else {
            return false;
        };
        l.chars()
            .skip((pos.col as usize).saturating_sub(1))
            .take(2)
            .eq("//".chars())
    }

    /// Whether the name is a usable identity (this module's or an `use`d module's).
    fn is_identity(&self, name: &str) -> bool {
        if self.idents.contains_key(ANY_IDENTITY) {
            return true;
        }
        let has = |m: &str, n: &str| self.idents.get(m).is_some_and(|s| s.contains(n));
        has(self.module, name)
            || self
                .out
                .imports
                .iter()
                .chain(&self.out.globs)
                .chain(&self.body_uses)
                .any(|i| {
                    let path = use_path(self.idents, self.module, &i.path);
                    has(&path, name)
                        // `use cast::門番`: one identity brought in
                        || i.local == name && path.rsplit_once("::").is_some_and(|(h, n)| has(h, n))
                })
    }

    /// Whether `module::name` is a declared identity (`self::name` is one of this module). `module` is the name of a `use`
    /// (its last word or its `as` name); one that is not `use`d is read as a path, and reported later.
    fn is_qualified_identity(&self, module: &str, name: &str) -> bool {
        let used = self
            .body_uses
            .iter()
            .rev()
            .chain(&self.out.imports)
            .find(|i| i.local == module)
            .map(|i| use_path(self.idents, self.module, &i.path));
        let module = match &used {
            Some(path) => path,
            None if module == "self" => self.module,
            None => module,
        };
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
        // `module::variable` (`story::ch1::gold` through modules)
        let mut words = vec![core::mem::take(&mut name)];
        while ep.at_path_sep() {
            ep.pos += 2;
            let Some((member, _)) = ep.ident().ok().flatten() else {
                return Ok(None);
            };
            words.push(member);
        }
        name = words.pop().expect("2 つ以上の語");
        module = Some((words.join("::"), pos));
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
                    let args = if member == "drain" {
                        ep.drain_args()?
                    } else {
                        ep.parse_call_args()?
                    };
                    if !ep.at_end()? {
                        return expr_after_method(line, off, pos).map(Some);
                    }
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

/// A line where more follows the call of a method in [`STATEMENT_METHODS`] (`xs.pop().unwrap_or(0)`, `xs.pop() == None`,
/// `f.join()?`): the whole line is one expression, a call statement when a call is what it does last.
#[inline(never)]
fn expr_after_method(line: &Line<'_>, off: usize, pos: Pos) -> PResult<Stmt> {
    let mut ep = ExprParser::new(line, off);
    let e = ep.parse_expr()?;
    ep.expect_end()?;
    Ok(match e {
        Expr::Method(..) => Stmt::MethodCall(e, pos),
        Expr::Try(ref inner, _) if super::ast::is_wait(inner) => Stmt::MethodCall(e, pos),
        e => Stmt::Collect(e, false),
    })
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
    let mut skip = 0;
    for (i, c) in s.char_indices() {
        if i < skip {
            continue;
        }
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
            '"' => match raw_string_end(s, i) {
                Some(end) => skip = end,
                None => in_str = true,
            },
            '\'' => {
                if let Some(end) = char_literal_end(s, i) {
                    skip = end;
                }
            }
            '{' => d += 1,
            '}' => d -= 1,
            _ => {}
        }
    }
    d
}

/// Reads a type name.
pub(crate) fn parse_type(ep: &mut ExprParser<'_>) -> PResult<TyName> {
    ep.parse_declared_type()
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
        let mutable = ep.eat_mut()?;
        ep.skip_ws()?;
        let (name, pos) = ep.expect_name()?;
        ep.expect_char(':')?;
        let mut_ref = ep.mut_ref_prefix()?;
        if let (Some(_), Some(at)) = (mutable, mut_ref) {
            return unexpected("&", at);
        }
        let amp = match mut_ref {
            None => ep.amp_prefix()?,
            Some(_) => None,
        };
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
            mutable,
            amp,
            ty,
            default,
        });
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
            ep.skip_ws()?;
            if ep.peek() == Some(')') {
                break;
            }
        } else {
            break;
        }
    }
    ep.expect_char(')')?;
    Ok(params)
}
