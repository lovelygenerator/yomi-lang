//! Line parsing: top-level declarations of a module (import, identity, variables, labels, types).

use super::*;
use crate::syntax::ast::{AssocTypeAst, OpArgsAst};

mod generics;
mod impls;
mod use_tree;
mod vis;
pub(crate) use generics::*;
pub(crate) use use_tree::*;
pub(crate) use vis::*;

impl<'a> Parser<'a> {
    pub(super) fn parse_module(&mut self) {
        while self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            self.enter_lowered(no);
            let mut off = indent_len(raw);
            let t = &raw[off..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if self.attr_line(raw, no, off) {
                continue;
            }
            // Where `pub` is (or would go): the start of the declaration
            let decl_at = Line::new(raw, no).pos(off);
            if let Some(n) = private_prefix(t) {
                // `private` is gone: declarations are private unless written with `pub`
                self.push(PErr {
                    code: DiagCode::PrivateRemoved,
                    args: vec![],
                    pos: decl_at,
                });
                off += n;
            }
            let mut scope = None;
            let public = pub_vis(&raw[off..]).map(|(n, vis)| {
                let at = Line::new(raw, no).pos(off);
                off += n;
                match vis {
                    Ok(v) => scope = v,
                    Err(()) => self.push(PErr {
                        code: DiagCode::InvalidVisibility,
                        args: vec![],
                        pos: at,
                    }),
                }
                at
            });
            let const_fn = const_fn_prefix(&raw[off..]).map(|n| {
                let at = Line::new(raw, no).pos(off);
                off += n;
                at
            });
            let infix = infix_prefix(&raw[off..]).map(|n| {
                let at = Line::new(raw, no).pos(off);
                off += n;
                at
            });
            let t = &raw[off..];
            let word = first_word(t);
            let rust = super::rust_only::at_line_start(t, true);
            self.infix_at = infix;
            self.const_fn_at = const_fn;
            // `pub use` re-exports what it brings in (the compiler checks what it can be written on)
            let reexport = (word == "use")
                .then(|| public.map(|_| scope.clone()))
                .flatten();
            match (declared_name(t), public) {
                (None, Some(_)) if word == "use" => {}
                // A label of a script DSL file is public without `pub` (the host and other scripts jump to it)
                (Some(_), None) if word == "label" && !self.core => {}
                (Some(name), None) => self.out.privates.push((name, decl_at)),
                (Some(name), Some(at)) => {
                    if let Some(scope) = scope {
                        self.out.privates.push((name.clone(), decl_at));
                        self.out.scopes.push((name, scope, at));
                    }
                }
                (None, Some(at)) if rust.is_none() => {
                    self.push(PErr {
                        code: DiagCode::PubNotAllowed,
                        args: vec![("what", DiagArg::Str(word.to_string()))],
                        pos: at,
                    });
                }
                (None, _) => {}
            }
            let taken = self.take_attrs(
                word,
                false,
                declared_name(t).map(crate::syntax::ast::AttrTarget::Item),
            );
            if let Some(head) = super::embed::head(t, off) {
                self.parse_embed(raw, no, off, head);
                continue;
            }
            let constant = is_const_decl(t);
            let joined = if matches!(word, "save" | "persistent" | "use") || constant {
                match self.join_statement(raw, no, off, off) {
                    Ok(j) => j,
                    Err(e) => {
                        self.push(e);
                        continue;
                    }
                }
            } else if matches!(word, "fn" | "label" | "impl" | "trait") {
                match self.join_header(raw, no, off) {
                    Ok(j) => j,
                    Err(e) => {
                        self.out.poisoned.extend(declared_name(t));
                        self.push(e);
                        continue;
                    }
                }
            } else {
                None
            };
            let full = match &joined {
                Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
                None => Line::new(raw, no),
            };
            let cut;
            let line = match item_semi(full.text) {
                Some(end) => {
                    cut = full.truncated(end);
                    &cut
                }
                None => &full,
            };
            let res: PResult<()> = match word {
                _ if constant => {
                    self.seen_decl = true;
                    self.parse_const(line, off)
                }
                "use" => self.parse_import(line, off, "use", reexport, decl_at),
                // The old form: read it as `use` (so that its uses are not reported again), then report it
                "import" if is_legacy_import(t) => self
                    .parse_import(line, off, "import", None, decl_at)
                    .and_then(|()| err(DiagCode::LegacyImport, vec![], line.pos(off))),
                "save" | "persistent" => {
                    self.seen_decl = true;
                    self.parse_var_decl(line, off, word == "persistent")
                }
                "label" | "fn" => {
                    self.seen_decl = true;
                    self.parse_label(line, off, word == "fn")
                }
                "identity" => {
                    self.seen_decl = true;
                    self.parse_identity(line, off)
                }
                "enum" | "struct" => {
                    self.seen_decl = true;
                    self.parse_type_decl(line, off, word == "enum")
                }
                "trait" => {
                    self.seen_decl = true;
                    self.parse_trait(line, off)
                }
                "type" => {
                    self.seen_decl = true;
                    self.parse_type_alias(line, off)
                }
                "impl" => {
                    self.seen_decl = true;
                    self.parse_impl(line, off)
                }
                _ if t.starts_with('}') => err(DiagCode::UnexpectedClose, vec![], line.pos(off)),
                _ if let Some(found) = super::foreign::fn_head(t) => {
                    if opens_block(raw) {
                        self.skip_block();
                    }
                    Err(super::foreign::report(found, line.pos(off)))
                }
                // A variable of the module: `save var`
                _ if let Some((what, _)) = super::foreign::declaration(t) => {
                    if opens_block(raw) {
                        self.skip_block();
                    }
                    let found = (what, Some("save var".to_string()));
                    Err(super::foreign::report(found, line.pos(off)))
                }
                _ if let Some((what, name)) = rust => {
                    if opens_block(raw) {
                        self.skip_block();
                    }
                    rust_only(what, &name, line.pos(off))
                }
                _ => {
                    if starts_block(word) && opens_block(raw) {
                        self.skip_block();
                    }
                    err(DiagCode::StatementOutsideLabel, vec![], line.pos(off))
                }
            };
            if let Err(e) = res {
                self.push(e);
            }
            self.record_attrs(taken);
        }
        self.drop_attrs();
    }

    /// Keeps `seen_decl` apart for the lines of each lowered block embedding.
    fn enter_lowered(&mut self, no: u32) {
        let at = self.lowered.iter().position(|r| r.contains(&no));
        if at == self.in_lowered.map(|(i, _)| i) {
            return;
        }
        if let Some((_, before)) = self.in_lowered.take() {
            self.seen_decl |= before;
        }
        if let Some(i) = at {
            self.in_lowered = Some((i, core::mem::take(&mut self.seen_decl)));
        }
    }

    /// A block embedding at the top level (`spec/language/03-items/08-embed.md` 3.8): the content of `script name { }` is
    /// skipped (it is lowered before parsing), and that of `script { }` is read as script DSL lines.
    fn parse_embed(&mut self, raw: &'a str, no: u32, off: usize, head: super::embed::Head) {
        use super::embed::Head;
        let pos = Line::new(raw, no).pos(off);
        let block = head != Head::Invalid || opens_block(raw);
        if head == Head::Invalid {
            self.push(PErr {
                code: DiagCode::InvalidEmbedHead,
                args: vec![],
                pos,
            });
        } else if !self.core || self.in_embed {
            self.push(PErr {
                code: DiagCode::EmbedNotAllowed,
                args: vec![],
                pos,
            });
        }
        if !block {
            return;
        }
        let indent = &raw[..indent_len(raw)];
        let Some(close) = super::embed::close(&self.lines, self.i, indent) else {
            if head != Head::Invalid {
                self.push(PErr {
                    code: DiagCode::UnclosedEmbed,
                    args: vec![],
                    pos,
                });
            }
            self.i = self.lines.len();
            return;
        };
        if head == Head::Script && self.core && !self.in_embed {
            let rest = self.lines.split_off(close);
            self.out.script_lines.push((
                Pos {
                    line: no + 1,
                    col: 1,
                },
                Pos {
                    line: close as u32 + 1,
                    col: 1,
                },
            ));
            self.core = false;
            self.in_embed = true;
            self.parse_module();
            self.core = true;
            self.in_embed = false;
            self.lines.extend(rest);
        }
        self.i = close + 1;
    }

    pub(super) fn parse_import(
        &mut self,
        line: &Line<'_>,
        off: usize,
        word: &str,
        reexport: Option<Option<VisScope>>,
        decl_at: Pos,
    ) -> PResult<()> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + word.len());
        let mut items = Vec::new();
        // The old form `import a.b` also separates levels with `.`
        let legacy = word == "import";
        parse_import_tree(&mut ep, &mut Vec::new(), &mut items, 0, legacy)?;
        ep.expect_end()?;
        for i in &mut items {
            i.decl_at = decl_at;
            i.reexport = reexport.clone();
            i.lowered = self.in_lowered.is_some();
        }
        let (globs, items): (Vec<Import>, Vec<Import>) =
            items.into_iter().partition(|i| i.local == GLOB);
        self.out.globs.extend(globs);
        self.out.imports.extend(items);
        if self.seen_decl {
            return err(DiagCode::ImportNotFirst, vec![], pos);
        }
        Ok(())
    }

    pub(super) fn parse_identity(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let mut ep = ExprParser::new(line, off + "identity".len());
        let (name, pos) = ep.expect_name()?;
        ep.expect_char('=')?;
        ep.skip_ws()?;
        let value_pos = ep.here();
        let value = ep.parse_expr()?;
        ep.expect_end()?;
        // The display name is a string literal (without `${expr}`)
        let (display, display_parts, display_at) = match value {
            Expr::Str(parts, at) if parts.iter().all(|p| matches!(p, StrPart::Text(..))) => (
                parts
                    .iter()
                    .filter_map(|p| match p {
                        StrPart::Text(t, ..) => Some(t.as_str()),
                        StrPart::Interp(..) => None,
                    })
                    .collect::<String>(),
                parts,
                at,
            ),
            _ => return err(DiagCode::NotConstant, vec![], value_pos),
        };
        self.out.identities.push(IdentityDecl {
            name,
            display,
            pos,
            display_parts,
            display_at,
        });
        Ok(())
    }

    /// `type name<params> = type`.
    pub(super) fn parse_type_alias(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let mut ep = ExprParser::new(line, off + "type".len());
        let (name, pos) = ep.expect_name()?;
        ep.skip_ws()?;
        let params = if ep.peek() == Some('<') {
            no_type_defaults(parse_type_params(&mut ep)?)?
        } else {
            Vec::new()
        };
        ep.skip_ws()?;
        ep.expect_char('=')?;
        let ty = parse_type(&mut ep)?;
        ep.expect_end()?;
        self.out.aliases.push(crate::syntax::ast::TypeAliasDecl {
            name,
            params,
            ty,
            pos,
        });
        Ok(())
    }

    /// `const name: type = constant expression` (the type can be omitted).
    pub(super) fn parse_const(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let d = self.read_const(line, off)?;
        self.out.consts.push(d);
        Ok(())
    }

    /// Reads `const name[: type] = value` (a failed one poisons its name).
    fn read_const(&mut self, line: &Line<'_>, off: usize) -> PResult<ConstDecl> {
        let mut ep = ExprParser::new(line, off + "const".len());
        let (name, pos) = ep.expect_name()?;
        let rest = (|| {
            ep.skip_ws()?;
            let ty = if ep.peek() == Some(':') {
                ep.bump();
                Some(ep.parse_declared_type()?)
            } else {
                None
            };
            ep.expect_char('=')?;
            let value = ep.parse_expr()?;
            ep.expect_end()?;
            Ok((ty, value))
        })();
        match rest {
            Ok((ty, value)) => Ok(ConstDecl {
                name,
                ty,
                value,
                pos,
            }),
            Err(e) => {
                self.out.poisoned.insert(name);
                Err(e)
            }
        }
    }

    /// `save var name: type = constant` and `persistent var name: type = constant`.
    pub(super) fn parse_var_decl(
        &mut self,
        line: &Line<'_>,
        off: usize,
        persistent: bool,
    ) -> PResult<()> {
        let keyword = if persistent { "persistent" } else { "save" };
        let mut ep = ExprParser::new(line, off + keyword.len());
        match ep.ident()? {
            Some((w, _)) if w == "var" => {}
            Some((w, p)) => return unexpected(&w, p),
            None => return unexpected_eol(ep.here()),
        }
        let (name, pos) = ep.expect_name()?;
        let rest = (|| {
            ep.expect_char(':')?;
            let ty = ep.parse_declared_type()?;
            ep.expect_char('=')?;
            let init = ep.parse_expr()?;
            ep.expect_end()?;
            Ok((ty, init))
        })();
        match rest {
            Ok((ty, init)) => {
                self.out.vars.push(VarDecl {
                    name,
                    ty,
                    init,
                    persistent,
                    pos,
                });
                Ok(())
            }
            Err(e) => {
                self.out.poisoned.insert(name);
                Err(e)
            }
        }
    }

    /// Reads `label` and `fn` declarations. A `fn` requires the `( )` of parameters (`fn name() { ... }`).
    pub(super) fn parse_label(&mut self, line: &Line<'_>, off: usize, is_fn: bool) -> PResult<()> {
        let keyword = if is_fn { "fn" } else { "label" };
        let mut ep = ExprParser::new(line, off + keyword.len());
        let (name, pos) = match ep.expect_name() {
            Ok(v) => v,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        // A `fn` declared in a body is named after the bodies that hold it (`outer::inner`), with a number when another block
        // of the body has one of that name (`outer::inner#2`)
        let name = if core::mem::take(&mut self.local_fn) {
            let first = format!("{}::{name}", self.outer_name);
            let free = |n: &String| self.out.fns.iter().all(|f| f.name != *n);
            core::iter::once(first.clone())
                .chain((2..).map(|k| format!("{first}#{k}")))
                .find(free)
                .unwrap_or(first)
        } else {
            name
        };
        let header = (|| {
            let mut params = Vec::new();
            let mut type_params = Vec::new();
            let mut ret = None;
            let mut yields = None;
            ep.skip_ws()?;
            if is_fn && ep.peek() == Some('<') {
                type_params = parse_type_params(&mut ep)?;
            }
            if is_fn {
                ep.expect_char('(')?;
            }
            if is_fn || ep.peek() == Some('(') {
                if !is_fn {
                    ep.bump();
                }
                params = parse_params(&mut ep)?;
                ep.skip_ws()?;
                if ep.rest().starts_with("->") {
                    ep.pos += 2;
                    ret = Some(parse_type(&mut ep)?).filter(|t| !t.is_unit());
                }
                if is_fn {
                    parse_where(&mut ep, &mut type_params)?;
                }
                ep.skip_ws()?;
                if !is_fn && first_word(ep.rest()) == "yields" {
                    ep.pos += "yields".len();
                    let mut types = Vec::new();
                    if ep.eat("(")? && !ep.eat(")")? {
                        loop {
                            types.push(parse_type(&mut ep)?);
                            if ep.eat(")")? {
                                break;
                            }
                            ep.expect_char(',')?;
                        }
                    }
                    yields = Some(types);
                }
            }
            ep.expect_char('{')?;
            Ok((type_params, params, ret, yields))
        })();
        let after = ep.pos;
        let (type_params, params, ret, yields) = match header {
            Ok(h) => h,
            Err(e) => {
                self.out.poisoned.insert(name);
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        let outer = core::mem::replace(&mut self.outer_name, name.clone());
        let body = if is_fn {
            self.parse_fn_body(line, after, pos)
        } else {
            let inline = (!matches!(ep.at_end(), Ok(true))).then_some(after);
            let (body, rest) = self.read_body(line, pos, inline);
            self.finish_body(line, rest);
            body
        };
        self.outer_name = outer;
        let (mut type_params, mut params) = (type_params, params);
        impl_params(&mut params, &mut type_params);
        let decl = LabelDecl {
            name,
            type_params,
            params,
            ret,
            yields,
            body,
            pos,
            infix: self.infix_at.take(),
            const_fn: self.const_fn_at.take(),
        };
        if is_fn {
            self.out.fns.push(decl);
        } else {
            self.out.labels.push(decl);
        }
        Ok(())
    }

    /// Reads a `struct` / `enum` declaration (multiple lines from `{` to the matching `}` together).
    pub(super) fn parse_type_decl(
        &mut self,
        line: &Line<'_>,
        off: usize,
        is_enum: bool,
    ) -> PResult<()> {
        let kw = if is_enum { "enum" } else { "struct" };
        let mut head = ExprParser::new(line, off + kw.len());
        // The built-in type names that are not reserved words still cannot name a type
        let named = head.expect_name().and_then(|(n, p)| {
            if matches!(n.as_str(), "list" | "map" | "fixed") {
                unexpected(&n, p)
            } else {
                Ok((n, p))
            }
        });
        let (name, pos) = match named {
            Ok(v) => v,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        // Join lines up to the matching `}` (without comments; one space between lines)
        let first = strip_comment(line.text).trim_end_matches([' ', '\t']);
        let mut text = first.to_string();
        let mut segs = vec![Seg {
            start: 0,
            line: line.no,
            col_base: 0,
        }];
        let mut depth: i32 = brace_balance(first);
        let opened = first.contains('{');
        while opened && depth > 0 && self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let code = strip_comment(raw);
            let stripped = code.trim_start_matches([' ', '\t']);
            text.push(' ');
            segs.push(Seg {
                start: text.len(),
                line: no,
                col_base: (code.len() - stripped.len()) as u32,
            });
            text.push_str(stripped.trim_end_matches([' ', '\t']));
            depth += brace_balance(stripped);
        }
        if opened && depth > 0 {
            self.out.poisoned.insert(name);
            return err(DiagCode::UnterminatedBlock, vec![], pos);
        }
        let jl = Line::joined(&text, line.no, segs);
        let res = (|| {
            let mut ep = ExprParser::new(&jl, off + kw.len());
            ep.expect_name()?;
            ep.skip_ws()?;
            let type_params = if ep.peek() == Some('<') {
                no_type_defaults(parse_type_params(&mut ep)?)?
            } else {
                Vec::new()
            };
            ep.skip_ws()?;
            // `struct Name(type, ...)`: a tuple struct, its fields named by position
            if !is_enum && ep.peek() == Some('(') {
                let (fields, privates, scopes) = parse_tuple_fields(&mut ep)?;
                ep.expect_end()?;
                return Ok((
                    type_params,
                    TypeDeclKind::Struct(fields),
                    (privates, scopes),
                    Vec::new(),
                ));
            }
            // `struct Name` (no braces): a struct with no fields
            if !is_enum && ep.peek().is_none() {
                return Ok((
                    type_params,
                    TypeDeclKind::Struct(Vec::new()),
                    (Vec::new(), Vec::new()),
                    Vec::new(),
                ));
            }
            ep.expect_char('{')?;
            let mut private_fields = (Vec::new(), Vec::new());
            let mut field_defaults = Vec::new();
            let kind = if is_enum {
                TypeDeclKind::Enum(parse_variants(&mut ep)?)
            } else {
                let parsed = parse_fields_private(&mut ep)?;
                private_fields = (parsed.privates, parsed.scopes);
                field_defaults = parsed.defaults;
                TypeDeclKind::Struct(parsed.fields)
            };
            ep.expect_end()?;
            Ok((type_params, kind, private_fields, field_defaults))
        })();
        match res {
            Ok((type_params, kind, (private_fields, field_scopes), field_defaults)) => {
                self.out.types.push(TypeDeclAst {
                    name,
                    pos,
                    type_params,
                    kind,
                    private_fields,
                    field_scopes,
                    field_defaults,
                });
                Ok(())
            }
            Err(e) => {
                self.out.poisoned.insert(name);
                Err(e)
            }
        }
    }
}

/// The fields of a struct (name, position, type).
type Fields = Vec<(String, Pos, TyName)>;

/// `(pub type, type, ...)` of a tuple struct: the fields `0`, `1`, ... and the private ones (those without `pub`), with where
/// `pub` would go.
fn parse_tuple_fields(ep: &mut ExprParser<'_>) -> PResult<TupleFields> {
    ep.expect_char('(')?;
    let mut fields = Vec::new();
    let mut privates = Vec::new();
    let mut scopes = Vec::new();
    loop {
        ep.skip_ws()?;
        if ep.peek() == Some(')') && !fields.is_empty() {
            break;
        }
        let pos = ep.here();
        let name = fields.len().to_string();
        if word_then_space(ep.rest(), "private") {
            return Err(PErr {
                code: DiagCode::PrivateRemoved,
                args: vec![],
                pos,
            });
        }
        match read_vis(ep.rest()) {
            Some((n, Ok(scope))) => {
                ep.pos += n;
                if let Some(scope) = scope {
                    privates.push((name.clone(), pos));
                    scopes.push((name.clone(), scope, pos));
                }
            }
            // `pub (int, str)`: `pub` before a tuple type
            Some((_, Err(()))) => {
                ep.pos += "pub".len();
                ep.skip_ws()?;
            }
            None => privates.push((name.clone(), pos)),
        }
        let ty = parse_type(ep)?;
        fields.push((name, pos, ty));
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
        } else {
            break;
        }
    }
    ep.expect_char(')')?;
    Ok((fields, privates, scopes))
}

/// The fields of a tuple `struct`, its private fields and the fields written with `pub(…)`.
type TupleFields = (Fields, Vec<(String, Pos)>, Vec<(String, VisScope, Pos)>);

/// Whether `rest` starts with the word `word` followed by a space or tab.
pub(crate) fn word_then_space(rest: &str, word: &str) -> bool {
    rest.strip_prefix(word)
        .is_some_and(|r| r.starts_with([' ', '\t']))
}

/// Replaces `Self` in a type name with `to`.
fn put_self(t: &mut TyName, to: &TyName) {
    // `Self::Item`: the associated type of the type the `impl` is for
    if let Some(name) = t.name.strip_prefix("Self::")
        && t.args.is_empty()
    {
        *t = TyName {
            name: format!("::{name}"),
            args: vec![TyName {
                pos: t.pos,
                ..to.clone()
            }],
            pos: t.pos,
        };
        return;
    }
    if t.name == "Self" && t.args.is_empty() {
        *t = TyName {
            pos: t.pos,
            ..to.clone()
        };
        return;
    }
    t.args.iter_mut().for_each(|a| put_self(a, to));
}

/// The name a declaration line declares (`None` for `use`).
fn declared_name(t: &str) -> Option<String> {
    let w = first_word(t);
    let mut rest = t[w.len()..].trim_start_matches([' ', '\t']);
    match w {
        "save" | "persistent" => {
            let v = first_word(rest);
            rest = rest[v.len()..].trim_start_matches([' ', '\t']);
        }
        "label" | "fn" | "struct" | "enum" | "trait" | "type" | "identity" | "const" => {}
        _ => return None,
    }
    let name = first_word(rest);
    (!name.is_empty()).then(|| crate::base::ident::normalize_name(name))
}

/// `type Output = T` in the body of an `impl` (the result type of an operator trait).
pub(crate) fn parse_output(line: &Line<'_>, off: usize) -> PResult<(String, TyName, Pos)> {
    let pos = line.pos(off);
    let mut ep = ExprParser::new(line, off + "type".len());
    let name = match ep.ident()? {
        Some((w, _)) => w,
        None => return unexpected_eol(ep.here()),
    };
    ep.skip_ws()?;
    ep.expect_char('=')?;
    let ty = parse_type(&mut ep)?;
    ep.skip_ws()?;
    if ep.peek() == Some(';') {
        ep.bump();
    }
    ep.expect_end()?;
    Ok((name, ty, pos))
}

/// `type Item` (with `: bounds` and `;` if written) in a trait: an associated type.
pub(crate) fn parse_assoc_type(line: &Line<'_>, off: usize) -> PResult<AssocTypeAst> {
    let mut ep = ExprParser::new(line, off + "type".len());
    let (name, pos) = ep.expect_name()?;
    let mut bounds = TypeParamAst {
        name: format!("Self::{name}"),
        pos,
        constraints: Vec::new(),
        op_args: Vec::new(),
        trait_args: Vec::new(),
        default: None,
    };
    ep.skip_ws()?;
    if ep.peek() == Some(':') {
        ep.bump();
        parse_bounds(
            &mut ep,
            &mut bounds.constraints,
            (&mut bounds.op_args, &mut bounds.trait_args),
        )?;
        ep.skip_ws()?;
    }
    if ep.peek() == Some(';') {
        ep.bump();
    }
    ep.expect_end()?;
    Ok(AssocTypeAst { name, pos, bounds })
}

/// Gives each parameter of the type `impl A + B` a type parameter of its own with those constraints (`fn f(x: impl A)`
/// is `fn f<T: A>(x: T)`). The type parameter is named after the type as written, which no written name can be.
fn impl_params(params: &mut [Param], tps: &mut Vec<TypeParamAst>) {
    for p in params.iter_mut() {
        if p.ty.name != "impl" || p.ty.args.is_empty() {
            continue;
        }
        let text = crate::syntax::canon::ty(&p.ty);
        let mut name = text.clone();
        let mut n = 1;
        while tps.iter().any(|t| t.name == name) {
            n += 1;
            name = format!("{text} #{n}");
        }
        let mut tp = TypeParamAst {
            name: name.clone(),
            pos: p.ty.pos,
            constraints: Vec::new(),
            op_args: Vec::new(),
            trait_args: Vec::new(),
            default: None,
        };
        for a in &p.ty.args {
            match Constraint::from_name(&a.name).filter(|_| a.args.is_empty()) {
                Some(c) => tp.constraints.push((c, a.pos)),
                None => {
                    if !a.args.is_empty() {
                        tp.trait_args.push((tp.constraints.len(), a.args.clone()));
                    }
                    tp.constraints
                        .push((Constraint::Trait(a.name.clone()), a.pos));
                }
            }
        }
        tps.push(tp);
        p.ty.name = name;
    }
}

/// `by self.field` after the type of an `impl Trait for Type`: the field the trait's other methods are passed on to.
pub(crate) fn parse_by(ep: &mut ExprParser<'_>) -> PResult<Option<(String, Pos)>> {
    ep.skip_ws()?;
    let save = ep.pos;
    match ep.ident()? {
        Some((w, at)) if w == "by" => {
            ep.skip_ws()?;
            match ep.ident()? {
                Some((w, _)) if w == "self" => {}
                Some((w, p)) => return unexpected(&w, p),
                None => return unexpected_char(ep.peek(), ep.here()),
            }
            ep.expect_char('.')?;
            let (field, _) = ep.expect_name()?;
            Ok(Some((field, at)))
        }
        _ => {
            ep.pos = save;
            Ok(None)
        }
    }
}
