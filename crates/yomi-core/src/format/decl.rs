//! The formatter: declarations.

use super::*;
use crate::syntax::parser::continuation::{Cmt, Joined};

impl<'a> Formatter<'a> {
    /// A line outside labels: a declaration.
    pub(super) fn top_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        if let Some(r) = self.attr_out(raw, no, off) {
            return r;
        }
        // The `;` that ends an item is dropped, as after statements (its comment is read from the line)
        let full = raw;
        let raw = crate::syntax::parser::item_semi(raw).map_or(raw, |end| &raw[..end]);
        if let Some((n, vis)) = crate::syntax::parser::decl_pub_vis(&raw[off..]) {
            let first = self.out.len();
            self.top_line(full, no, off + n)?;
            if let Some(t) = first_code(&mut self.out[first..]) {
                t.insert_str(0, &vis_text(&raw[off..off + n], &vis));
            }
            return Ok(());
        }
        if let Some(n) = crate::syntax::parser::decl_const_fn_prefix(&raw[off..]) {
            let first = self.out.len();
            self.top_line(full, no, off + n)?;
            if let Some(t) = first_code(&mut self.out[first..]) {
                t.insert_str(0, "const ");
            }
            return Ok(());
        }
        if let Some(n) = crate::syntax::parser::decl_infix_prefix(&raw[off..]) {
            let first = self.out.len();
            self.top_line(full, no, off + n)?;
            if let Some(t) = first_code(&mut self.out[first..]) {
                t.insert_str(0, "infix ");
            }
            return Ok(());
        }
        let t = &raw[off..];
        let word = first_word(t);
        if t.starts_with('}') {
            return Err(FormatError::Unverified);
        }
        let constant = crate::syntax::parser::decl_is_const(t);
        let joined = if matches!(word, "save" | "persistent" | "use") || constant {
            syntax(self.p.join_statement(raw, no, off, off))?
        } else if matches!(word, "fn" | "label" | "impl" | "trait") {
            syntax(self.p.join_header(raw, no, off))?
        } else {
            None
        };
        let joined = if constant || matches!(word, "save" | "persistent") {
            let joined = joined.map(|j| self.mark_chains(&j).unwrap_or(j));
            match self.flows_of(raw, no, off, joined) {
                Some((j, _)) => j,
                None => {
                    self.keep_decl(raw, no, off);
                    return Ok(());
                }
            }
        } else {
            joined
        };
        let mut comment = comment_of(self.p.lines[self.p.i - 1]);
        // The groups of brackets over several lines are laid out as in statements (15.6)
        let mut marked = String::new();
        let mut pair = None;
        let mut marked_segs = Vec::new();
        if matches!(word, "use" | "fn" | "label") {
            // Their lines and comments are written below
        } else if let Some(j) = &joined
            && let Some(l) = super::layout::Layout::new(j, false)
        {
            let (m, segs, used) = l.marked_text();
            marked = m;
            comment = None;
            pair = Some((l, used));
            marked_segs = segs;
        } else if let Some(j) = &joined
            && j.blocks.is_empty()
        {
            comment = self.joined_comments(j);
        }
        let line = match (&joined, &pair) {
            (Some(_), Some(_)) => Line::joined(&marked, no, marked_segs),
            (Some(j), None) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            _ => Line::new(raw, no),
        };
        self.layout = pair;
        match word {
            _ if constant => {
                let mut ep = ExprParser::new(&line, off + "const".len());
                let (name, _) = syntax(ep.expect_name())?;
                let name = canon::name(&name).into_owned();
                syntax(ep.skip_ws())?;
                let ty = if ep.peek() == Some(':') {
                    ep.bump();
                    Some(syntax(ep.parse_type_name())?)
                } else {
                    None
                };
                syntax(ep.expect_char('='))?;
                let value = syntax(ep.parse_expr())?;
                let head = match ty {
                    Some(t) => format!("const {name}: {}", canon::ty(&t)),
                    None => format!("const {name}"),
                };
                self.line(with_comment(
                    format!("{head} = {}", canon::expr(&value)),
                    comment,
                ));
            }
            "use" => self.use_lines(raw, no, off, joined.as_ref())?,
            "identity" => {
                let mut ep = ExprParser::new(&line, off + "identity".len());
                let (name, _) = syntax(ep.expect_name())?;
                let name = canon::name(&name).into_owned();
                syntax(ep.expect_char('='))?;
                syntax(ep.skip_ws())?;
                let value = syntax(ep.parse_expr())?;
                self.line(with_comment(
                    format!("identity {name} = {}", canon::expr(&value)),
                    comment,
                ));
            }
            "save" | "persistent" => {
                let mut ep = ExprParser::new(&line, off + word.len());
                syntax(ep.ident())?;
                let (name, _) = syntax(ep.expect_name())?;
                let name = canon::name(&name).into_owned();
                syntax(ep.expect_char(':'))?;
                let ty = syntax(ep.parse_type_name())?;
                syntax(ep.expect_char('='))?;
                let init = syntax(ep.parse_expr())?;
                self.line(with_comment(
                    format!(
                        "{word} var {name}: {} = {}",
                        canon::ty(&ty),
                        canon::expr(&init)
                    ),
                    comment,
                ));
            }
            "label" | "fn" => {
                let comments = head_comments(joined.as_ref(), comment, no);
                self.label_header(&line, off, word == "fn", comments)?;
            }
            "struct" | "enum" => self.type_decl(raw, full, no, off, word == "enum")?,
            "type" => {
                let mut ep = ExprParser::new(&line, off + "type".len());
                let (name, _) = syntax(ep.expect_name())?;
                let name = canon::name(&name).into_owned();
                syntax(ep.skip_ws())?;
                let tps = if ep.peek() == Some('<') {
                    syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?
                } else {
                    Vec::new()
                };
                syntax(ep.expect_char('='))?;
                let ty = syntax(parse_type(&mut ep))?;
                syntax(ep.expect_end())?;
                self.line(with_comment(
                    format!(
                        "type {name}{} = {}",
                        canon::type_params(&tps),
                        canon::ty(&ty)
                    ),
                    comment,
                ));
            }
            "trait" => {
                let mut ep = ExprParser::new(&line, off + "trait".len());
                let (name, _) = syntax(ep.expect_name())?;
                let name = canon::name(&name).into_owned();
                syntax(ep.skip_ws())?;
                let tps = if ep.peek() == Some('<') {
                    syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?
                } else {
                    Vec::new()
                };
                let supers = syntax(crate::syntax::parser::decl::parse_supertraits(&mut ep))?
                    .map(|p| format!(": {}", canon::bounds(&p)))
                    .unwrap_or_default();
                let wh = where_text(&mut ep, &tps)?;
                syntax(ep.skip_ws())?;
                syntax(ep.expect_char('{'))?;
                let body = syntax(crate::syntax::parser::decl::items_body(&mut ep, &line))?;
                let (end, opens) = self.members_text(raw, &line, no, body)?;
                self.line(with_comment(
                    format!(
                        "trait {name}{}{supers}{wh} {{{end}",
                        canon::type_params(&tps)
                    ),
                    comment,
                ));
                if opens {
                    self.ctx.push(Ctx::Members);
                }
            }
            "impl" => {
                let mut ep = ExprParser::new(&line, off + "impl".len());
                syntax(ep.skip_ws())?;
                let tps = if ep.peek() == Some('<') {
                    syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?
                } else {
                    Vec::new()
                };
                let inherent = !line.text[off + "impl".len()..]
                    .split(|c: char| !crate::base::ident::is_ident_continue(c))
                    .any(|w| w == "for");
                if inherent {
                    let target = syntax(parse_type(&mut ep))?;
                    let wh = where_text(&mut ep, &tps)?;
                    syntax(ep.expect_char('{'))?;
                    let body = syntax(crate::syntax::parser::decl::items_body(&mut ep, &line))?;
                    let (end, opens) = self.members_text(raw, &line, no, body)?;
                    self.line(with_comment(
                        format!(
                            "impl{} {}{wh} {{{end}",
                            canon::type_params(&tps),
                            canon::ty(&target),
                        ),
                        comment,
                    ));
                    if opens {
                        self.ctx.push(Ctx::Members);
                    }
                    return Ok(());
                }
                let (mut tr, _) = syntax(ep.expect_path_head())?;
                syntax(ep.path_tail(&mut tr))?;
                syntax(ep.skip_ws())?;
                if ep.peek() == Some('<') {
                    let args = syntax(crate::syntax::parser::decl::parse_trait_args(&mut ep))?;
                    let args: Vec<String> = args.iter().map(canon::ty).collect();
                    tr = format!("{tr}<{}>", args.join(", "));
                }
                match syntax(ep.ident())? {
                    Some((w, _)) if w == "for" => {}
                    _ => return Err(FormatError::Unverified),
                }
                let target = syntax(parse_type(&mut ep))?;
                let by = syntax(crate::syntax::parser::decl::parse_by(&mut ep))?
                    .map_or_else(String::new, |(f, _)| {
                        format!(" by self.{}", canon::name(&f))
                    });
                let wh = where_text(&mut ep, &tps)?;
                syntax(ep.expect_char('{'))?;
                let body = syntax(crate::syntax::parser::decl::items_body(&mut ep, &line))?;
                let (end, opens) = self.members_text(raw, &line, no, body)?;
                self.line(with_comment(
                    format!(
                        "impl{} {tr} for {}{by}{wh} {{{end}",
                        canon::type_params(&tps),
                        canon::ty(&target),
                    ),
                    comment,
                ));
                if opens {
                    self.ctx.push(Ctx::Members);
                }
            }
            _ => return Err(FormatError::Unverified),
        }
        Ok(())
    }

    /// What follows `{` in the formatted header of a `trait` or `impl`, and whether its members follow on the next lines.
    /// A one-line body keeps its members on the line (`{ fn a() -> int { 1 } fn b(&self) -> int; }` becomes
    /// `{ fn a() -> int { 1 } fn b(&self) -> int }`).
    fn members_text(
        &mut self,
        raw: &'a str,
        line: &Line<'_>,
        no: u32,
        body: crate::syntax::parser::decl::ItemsBody,
    ) -> FResult<(String, bool)> {
        use crate::syntax::parser::decl::ItemsBody;
        let (after, close) = match body {
            ItemsBody::Empty => return Ok(("}".to_string(), false)),
            ItemsBody::Lines => return Ok((String::new(), true)),
            ItemsBody::Inline(after, close) => (after, close),
        };
        // The members are read from the source line itself, so the header must not be joined from several lines
        if !raw.starts_with(line.text) {
            return Err(FormatError::Unverified);
        }
        let mut parts: Vec<String> = Vec::new();
        for (a, b) in crate::syntax::parser::split_items(&raw[after..close]) {
            let (depth, start) = (self.ctx.len(), self.out.len());
            self.member_line(&raw[..after + b], no, after + a)?;
            if self.ctx.len() != depth {
                return Err(FormatError::Unverified);
            }
            for o in self.out.drain(start..) {
                match o {
                    Out::Line(_, t) => parts.push(t),
                    _ => return Err(FormatError::Unverified),
                }
            }
        }
        let mut text = String::new();
        for (i, p) in parts.iter().enumerate() {
            if i > 0 {
                let prev = &parts[i - 1];
                text.push_str(
                    if crate::syntax::parser::starts_fn_item(prev) && prev.ends_with('}') {
                        " "
                    } else {
                        "; "
                    },
                );
            }
            text.push_str(p);
        }
        Ok((format!(" {text} }}"), false))
    }

    /// A line among the methods of a `trait` or `impl`: a method header, or the closing `}`.
    pub(super) fn member_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let t = &raw[off..];
        if t.starts_with('}') {
            return self.close_line(raw, no, off);
        }
        if let Some(r) = self.attr_out(raw, no, off) {
            return r;
        }
        let comment = comment_of(raw);
        let raw = crate::syntax::parser::item_semi(raw).map_or(raw, |end| &raw[..end]);
        let joined = syntax(self.p.join_header(raw, no, off))?;
        let full = match &joined {
            Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            None => Line::new(raw, no),
        };
        let line =
            full.truncated(crate::syntax::parser::item_semi(full.text).unwrap_or(full.text.len()));
        if first_word(t) == "type" {
            // `type Item = int` in an `impl`, `type Item: Bound` in a trait (`;` may end either, as in Rust)
            let decl = crate::syntax::parser::decl::parse_output(&line, off);
            let text = match decl {
                Ok((name, ty, _)) => format!("type {} = {}", canon::name(&name), canon::ty(&ty)),
                Err(_) => {
                    let a = syntax(crate::syntax::parser::decl::parse_assoc_type(&line, off))?;
                    if a.bounds.constraints.is_empty() {
                        format!("type {}", canon::name(&a.name))
                    } else {
                        format!(
                            "type {}: {}",
                            canon::name(&a.name),
                            canon::bounds(&a.bounds)
                        )
                    }
                }
            };
            self.line(with_comment(text, comment));
            return Ok(());
        }
        let (public, off) = match crate::syntax::parser::decl_pub_vis(t) {
            Some((n, vis)) => (vis_text(&t[..n], &vis), off + n),
            None => (String::new(), off),
        };
        if crate::syntax::parser::decl_is_const(&raw[off..]) {
            let mut ep = ExprParser::new(&line, off + "const".len());
            let (name, _) = syntax(ep.expect_name())?;
            let name = canon::name(&name).into_owned();
            syntax(ep.skip_ws())?;
            let ty = if ep.peek() == Some(':') {
                ep.bump();
                Some(syntax(ep.parse_type_name())?)
            } else {
                None
            };
            syntax(ep.skip_ws())?;
            // A trait may leave out the value (`const MAX: int`), and `;` may end it as in Rust
            let value = if ep.peek() == Some('=') || ty.is_none() {
                syntax(ep.expect_char('='))?;
                Some(syntax(ep.parse_expr())?)
            } else {
                None
            };
            syntax(ep.skip_ws())?;
            if ep.peek() == Some(';') {
                ep.bump();
            }
            syntax(ep.expect_end())?;
            let head = match ty {
                Some(t) => format!("const {name}: {}", canon::ty(&t)),
                None => format!("const {name}"),
            };
            let value = value
                .map(|v| format!(" = {}", canon::expr(&v)))
                .unwrap_or_default();
            self.line(with_comment(format!("{public}{head}{value}"), comment));
            return Ok(());
        }
        let (constant, off) = match crate::syntax::parser::decl_const_fn_prefix(&raw[off..]) {
            Some(n) => (true, off + n),
            None => (false, off),
        };
        if first_word(&raw[off..]) != "fn" {
            return Err(FormatError::Unverified);
        }
        let mut ep = ExprParser::new(&line, off + "fn".len());
        let (name, _) = syntax(ep.expect_name())?;
        let name = canon::name(&name).into_owned();
        syntax(ep.skip_ws())?;
        let tps = if ep.peek() == Some('<') {
            syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?
        } else {
            Vec::new()
        };
        let open = ep.here();
        syntax(ep.expect_char('('))?;
        syntax(ep.skip_ws())?;
        let before = ep.pos;
        let self_amp = syntax(ep.amp_prefix())?.is_some();
        let self_mut = syntax(ep.mut_ref_prefix())?.is_some();
        let self_plain_mut = !self_mut && syntax(ep.eat_mut())?.is_some();
        syntax(ep.skip_ws())?;
        let has_self = matches!(syntax(ep.ident())?, Some((w, _)) if w == "self");
        let params = if !has_self {
            ep.pos = before;
            syntax(parse_params(&mut ep))?
        } else {
            syntax(ep.skip_ws())?;
            if ep.peek() == Some(',') {
                ep.bump();
                syntax(parse_params(&mut ep))?
            } else {
                syntax(ep.expect_char(')'))?;
                Vec::new()
            }
        };
        let close = line.pos(ep.pos - 1).line;
        syntax(ep.skip_ws())?;
        let mut ret = None;
        if ep.rest().starts_with("->") {
            ep.pos += 2;
            ret = Some(syntax(parse_type(&mut ep))?).filter(|t| !t.is_unit());
        }
        let wh = where_text(&mut ep, &tps)?;
        syntax(ep.skip_ws())?;
        let body = ep.peek() == Some('{');
        if body {
            ep.bump();
        } else {
            syntax(ep.expect_end())?;
        }
        let after = ep.pos;
        let mut ps: Vec<(u32, String)> = Vec::new();
        if has_self {
            ps.push((
                line.pos(before).line,
                if self_mut {
                    "&mut self"
                } else if self_plain_mut {
                    "mut self"
                } else if self_amp {
                    "&self"
                } else {
                    "self"
                }
                .to_string(),
            ));
        }
        ps.extend(params.iter().map(|p| (p.pos.line, param_text(p))));
        let head = format!(
            "{}{}fn {name}{}",
            public,
            if constant { "const " } else { "" },
            canon::type_params(&tps),
        );
        let (mut text, comment) = self.params_text(
            head,
            &ps,
            (open.line, close),
            head_comments(joined.as_ref(), comment, no),
        );
        if let Some(r) = &ret {
            text.push_str(&format!(" -> {}", canon::ty(r)));
        }
        text.push_str(&wh);
        if !body {
            self.line(with_comment(text, comment));
            return Ok(());
        }
        self.fn_header_line(&line, after, text + " {", comment)
    }

    /// Keeps the lines of a declaration as written. What is before `off` in the first one (`pub `) is left out, as
    /// [`Formatter::top_line`] adds it.
    fn keep_decl(&mut self, raw: &str, no: u32, off: usize) {
        let indent = raw.len() - raw.trim_start_matches([' ', '\t']).len();
        let first = self.out.len();
        self.keep_lines(no as usize - 1, indent);
        if let Some(Out::Line(_, t)) = self.out.get_mut(first) {
            t.drain(..off - indent);
        }
    }

    /// A `use` (`off` is after a `pub`). One whose comments would lose their place is kept as written.
    fn use_lines(
        &mut self,
        raw: &str,
        no: u32,
        off: usize,
        joined: Option<&crate::syntax::parser::continuation::Joined>,
    ) -> FResult<()> {
        if joined.is_some_and(|j| {
            let last = j.segs.last().map_or(no, |s| s.line);
            j.comments.iter().any(|c| c.only || c.line != last)
        }) {
            self.keep_decl(raw, no, off);
            return Ok(());
        }
        let comment = comment_of(self.p.lines[self.p.i - 1]);
        let code = match joined {
            Some(j) => written_lines(j, off),
            None => strip_comment(&raw[off..]).to_string(),
        };
        let code = code.trim();
        let code = code.strip_suffix(';').unwrap_or(code);
        let text = import_text(&code["use".len()..])?;
        let d = self.depth();
        for l in with_comment(format!("use {text}"), comment).split('\n') {
            self.out.push(Out::Line(d, l.to_string()));
        }
        Ok(())
    }

    /// A `fn` or an `use` written in a `fn` body.
    pub(super) fn local_item_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let comment = comment_of(raw);
        if first_word(&raw[off..]) == "use" {
            let joined = syntax(self.p.join_statement(raw, no, off, off))?;
            return self.use_lines(raw, no, off, joined.as_ref());
        }
        let joined = syntax(self.p.join_header(raw, no, off))?;
        let line = match &joined {
            Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            None => Line::new(raw, no),
        };
        self.label_header(
            &line,
            off,
            true,
            head_comments(joined.as_ref(), comment, no),
        )
    }

    fn label_header(
        &mut self,
        line: &Line<'_>,
        off: usize,
        is_fn: bool,
        comments: Vec<Cmt>,
    ) -> FResult<()> {
        let (text, after, comment) = self.label_head_text(line, off, is_fn, Some(comments))?;
        if is_fn {
            return self.fn_header_line(line, after, text, comment);
        }
        let (text, ctx) = self.inline_chain(line, after, text, false)?;
        self.line(with_comment(text, comment));
        self.ctx.extend(ctx);
        Ok(())
    }

    /// A `fn` or an `use` in a one-line block (the whole of `line` from `off`), when it is one.
    pub(super) fn inline_item(&mut self, line: &Line<'_>, off: usize) -> FResult<Option<String>> {
        let code = strip_comment(&line.text[off..]).trim();
        match first_word(code) {
            "use" => import_text(&code["use".len()..]).map(|t| Some(format!("use {t}"))),
            "fn" if self.p.block_args == 0 => {
                let (text, after, _) = self.label_head_text(line, off, true, None)?;
                match self.fn_chain(line, after, text)? {
                    (text, None) => Ok(Some(text)),
                    _ => Err(FormatError::Unverified),
                }
            }
            _ => Ok(None),
        }
    }

    /// The head of a `label` or a `fn` up to its `{`, the byte position after it, and the comment at its end. Without
    /// `comments` (in a one-line block), it is one line.
    fn label_head_text(
        &mut self,
        line: &Line<'_>,
        off: usize,
        is_fn: bool,
        comments: Option<Vec<Cmt>>,
    ) -> FResult<(String, usize, Option<String>)> {
        let kw = if is_fn { "fn" } else { "label" };
        let mut ep = ExprParser::new(line, off + kw.len());
        let (name, _) = syntax(ep.expect_name())?;
        let name = canon::name(&name).into_owned();
        let mut params = Vec::new();
        let mut ret = None;
        let mut yields: Option<Vec<TyName>> = None;
        let mut parens = is_fn;
        let mut lines = (0, 0);
        syntax(ep.skip_ws())?;
        let mut type_params = Vec::new();
        if is_fn && ep.peek() == Some('<') {
            type_params = syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?;
        }
        syntax(ep.skip_ws())?;
        lines.0 = ep.here().line;
        if is_fn {
            syntax(ep.expect_char('('))?;
        }
        if is_fn || ep.peek() == Some('(') {
            if !is_fn {
                ep.bump();
            }
            parens = true;
            params = syntax(parse_params(&mut ep))?;
            lines.1 = line.pos(ep.pos - 1).line;
            syntax(ep.skip_ws())?;
            if ep.rest().starts_with("->") {
                ep.pos += 2;
                ret = Some(syntax(parse_type(&mut ep))?).filter(|t| !t.is_unit());
            }
            syntax(ep.skip_ws())?;
            if !is_fn && first_word(ep.rest()) == "yields" {
                ep.pos += "yields".len();
                let mut types = Vec::new();
                if syntax(ep.eat("("))? && !syntax(ep.eat(")"))? {
                    loop {
                        types.push(syntax(parse_type(&mut ep))?);
                        if syntax(ep.eat(")"))? {
                            break;
                        }
                        syntax(ep.expect_char(','))?;
                    }
                }
                yields = Some(types);
            }
        }
        let wh = where_text(&mut ep, &type_params)?;
        syntax(ep.expect_char('{'))?;
        let after = ep.pos;
        let mut text = format!("{kw} {name}{}", canon::type_params(&type_params));
        let comment;
        if parens && (is_fn || !params.is_empty() || ret.is_some() || yields.is_some()) {
            let ps: Vec<_> = params.iter().map(|p| (p.pos.line, param_text(p))).collect();
            if comments.is_none() {
                lines.1 = lines.0;
            }
            (text, comment) = self.params_text(text, &ps, lines, comments.unwrap_or_default());
            if let Some(r) = &ret {
                text.push_str(&format!(" -> {}", canon::ty(r)));
            }
            match &yields {
                Some(ts) if ts.is_empty() => text.push_str(" yields"),
                Some(ts) => {
                    let ts: Vec<String> = ts.iter().map(canon::ty).collect();
                    text.push_str(&format!(" yields({})", ts.join(", ")));
                }
                None => {}
            }
        } else {
            comment = self.place_comments(self.out.len(), comments.unwrap_or_default());
        }
        text.push_str(&wh);
        text.push_str(" {");
        Ok((text, after, comment))
    }

    /// The parameters after `head` (`fn f`). Those between brackets on two lines (`open`, `close`) go on lines of their own,
    /// which are written here, and what is returned is the start of the last line (`)`). `params` are the lines they start
    /// on and their texts. The comment for the end of the last line is returned too.
    fn params_text(
        &mut self,
        head: String,
        params: &[(u32, String)],
        (open, close): (u32, u32),
        mut comments: Vec<Cmt>,
    ) -> (String, Option<String>) {
        let first = self.out.len();
        if open == close || params.is_empty() {
            let comment = self.place_comments(first, comments);
            let ps: Vec<&str> = params.iter().map(|p| p.1.as_str()).collect();
            return (format!("{head}({})", ps.join(", ")), comment);
        }
        let d = self.depth();
        let mut take = |from: u32, to: u32| {
            let (inside, rest) = core::mem::take(&mut comments)
                .into_iter()
                .partition(|c| from <= c.line && c.line < to);
            comments = rest;
            let inside: Vec<Cmt> = inside;
            inside
        };
        // A comment at the end of a line goes with the last parameter that starts on it or before it
        let start = take(open, params[0].0);
        let (mut own, trailing): (Vec<_>, Vec<_>) = start.into_iter().partition(|c| c.only);
        let (before, end) = super::layout::split_last_trailing(
            trailing.into_iter().map(|c| (c.text, false)).collect(),
        );
        self.out
            .push(Out::Line(d, with_comment(format!("{head}("), end)));
        for c in before {
            self.out.push(Out::Line(d + 1, c));
        }
        for (i, (line, text)) in params.iter().enumerate() {
            for c in own.drain(..) {
                self.out.push(Out::Line(d + 1, c.text));
            }
            let next = params.get(i + 1).map_or(close, |p| p.0);
            let (only, trailing): (Vec<_>, Vec<_>) =
                take(*line, next).into_iter().partition(|c| c.only);
            own = only;
            let (before, end) = super::layout::split_last_trailing(
                trailing.into_iter().map(|c| (c.text, false)).collect(),
            );
            for c in before {
                self.out.push(Out::Line(d + 1, c));
            }
            self.out
                .push(Out::Line(d + 1, with_comment(format!("{text},"), end)));
        }
        for c in own {
            self.out.push(Out::Line(d + 1, c.text));
        }
        (")".to_string(), self.place_comments(first, comments))
    }

    /// Writes the comments of a header at `at` (before it), except the one at its end, which is returned.
    fn place_comments(&mut self, at: usize, comments: Vec<Cmt>) -> Option<String> {
        let comments = comments.into_iter().map(|c| (c.text, c.only)).collect();
        let (before, end) = super::layout::split_last_trailing(comments);
        let d = self.depth();
        self.out
            .splice(at..at, before.into_iter().map(|c| Out::Line(d, c)));
        end
    }

    /// The header of a `fn` (`text`) with its body, when that is a one-line block.
    fn fn_chain(
        &mut self,
        line: &Line<'_>,
        after: usize,
        text: String,
    ) -> FResult<(String, Option<Ctx>)> {
        let saved = core::mem::replace(&mut self.p.fn_body, true);
        let r = self.inline_chain(line, after, text, false);
        self.p.fn_body = saved;
        r
    }

    /// Writes the header of a `fn` (`text` ends with `{`, `after` is the byte position after it) and opens its body, or,
    /// when the body is a one-line block (`fn f() -> int { 1 }`), writes it on the same line.
    fn fn_header_line(
        &mut self,
        line: &Line<'_>,
        after: usize,
        text: String,
        comment: Option<String>,
    ) -> FResult<()> {
        let (text, ctx) = self.fn_chain(line, after, text)?;
        self.line(with_comment(text, comment));
        if ctx.is_some() {
            self.open_fn();
        }
        Ok(())
    }

    /// A `struct` or `enum`. One line stays one line. Over several lines, each field or variant gets a line, and the
    /// types of the fields of a `struct` are aligned (15.5, 15.11).
    /// `full` is the first line as written (with the `;` that `raw` leaves out), for its comment.
    fn type_decl(
        &mut self,
        raw: &'a str,
        full: &'a str,
        no: u32,
        off: usize,
        is_enum: bool,
    ) -> FResult<()> {
        let kw = if is_enum { "enum" } else { "struct" };
        let mut phys = vec![raw];
        let first = strip_comment(raw).trim_end_matches([' ', '\t']);
        let mut depth: i32 = brace_balance(first);
        let mut text = first.to_string();
        let mut segs = vec![Seg {
            start: 0,
            line: no,
            col_base: 0,
        }];
        while first.contains('{') && depth > 0 && self.p.i < self.p.lines.len() {
            let l = self.p.lines[self.p.i];
            let n = self.p.i as u32 + 1;
            self.p.i += 1;
            let code = strip_comment(l);
            let stripped = code.trim_start_matches([' ', '\t']);
            text.push(' ');
            segs.push(Seg {
                start: text.len(),
                line: n,
                col_base: (code.len() - stripped.len()) as u32,
            });
            text.push_str(stripped.trim_end_matches([' ', '\t']));
            depth += brace_balance(stripped);
            phys.push(l);
        }
        let jl = Line::joined(&text, no, segs);
        let mut ep = ExprParser::new(&jl, off + kw.len());
        let (name, _) = syntax(ep.expect_name())?;
        let name = canon::name(&name).into_owned();
        syntax(ep.skip_ws())?;
        let tps = if ep.peek() == Some('<') {
            syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?
        } else {
            Vec::new()
        };
        let name = format!("{name}{}", canon::type_params(&tps));
        syntax(ep.skip_ws())?;
        // A tuple struct `struct Name(pub type, type)`
        if !is_enum && ep.peek() == Some('(') {
            ep.bump();
            let mut parts = Vec::new();
            loop {
                syntax(ep.skip_ws())?;
                if ep.peek() == Some(')') && !parts.is_empty() {
                    break;
                }
                let vis = match crate::syntax::parser::decl_read_vis(ep.rest()) {
                    Some((n, Ok(scope))) => {
                        ep.pos += n;
                        VisScope::text_of(scope.as_ref()) + " "
                    }
                    // `pub (int, str)`: `pub` before a tuple type
                    Some((_, Err(()))) => {
                        ep.pos += "pub".len();
                        syntax(ep.skip_ws())?;
                        "pub ".to_string()
                    }
                    None => String::new(),
                };
                let ty = syntax(parse_type(&mut ep))?;
                parts.push(format!("{vis}{}", canon::ty(&ty)));
                syntax(ep.skip_ws())?;
                if ep.peek() == Some(',') {
                    ep.bump();
                } else {
                    break;
                }
            }
            syntax(ep.expect_char(')'))?;
            syntax(ep.expect_end())?;
            self.line(with_comment(
                format!("{kw} {name}({})", parts.join(", ")),
                comment_of(full),
            ));
            return Ok(());
        }
        // `struct Name` (no braces) keeps its form
        if !is_enum && ep.peek().is_none() {
            self.line(with_comment(format!("{kw} {name}"), comment_of(full)));
            return Ok(());
        }
        syntax(ep.expect_char('{'))?;
        // The items: (line number, text without the separator, width of the name part for a struct)
        // The variants whose fields are written over several lines: their first and last lines, and their fields
        let mut long: Vec<(u32, u32, Vec<FieldLine>)> = Vec::new();
        let items: Vec<(u32, String, String)> = if is_enum {
            let variants = syntax(parse_variants(&mut ep))?;
            for v in &variants {
                let close = variant_close(&jl, v);
                if close > v.pos.line {
                    long.push((v.pos.line, close, long_variant(v)));
                }
            }
            variants
                .into_iter()
                .map(|v| {
                    let t = if let Some(fs) = &v.fields {
                        let parts: Vec<String> = fs
                            .iter()
                            .zip(&v.args)
                            .map(
                                |((n, _), t)| match v.defaults.iter().find(|(d, _)| d == n) {
                                    Some((_, e)) => {
                                        format!("{n}: {} = {}", canon::ty(t), canon::expr(e))
                                    }
                                    None => format!("{n}: {}", canon::ty(t)),
                                },
                            )
                            .collect();
                        if parts.is_empty() {
                            format!("{} {{}}", canon::name(&v.name))
                        } else {
                            format!("{} {{ {} }}", canon::name(&v.name), parts.join(", "))
                        }
                    } else if let Some(d) = &v.disc {
                        format!("{} = {}", canon::name(&v.name), canon::expr(d))
                    } else if v.args.is_empty() {
                        canon::name(&v.name).into_owned()
                    } else {
                        let a: Vec<String> = v.args.iter().map(canon::ty).collect();
                        format!("{}({})", canon::name(&v.name), a.join(", "))
                    };
                    (v.pos.line, String::new(), t)
                })
                .collect()
        } else {
            let parsed = syntax(parse_fields_private(&mut ep))?;
            parsed
                .fields
                .into_iter()
                .map(|(n, pos, ty)| {
                    let vis = match parsed.scopes.iter().find(|(p, _, _)| *p == n) {
                        Some((_, scope, _)) => scope.text() + " ",
                        None if parsed.privates.iter().any(|(p, _)| *p == n) => String::new(),
                        None => "pub ".to_string(),
                    };
                    let ty = match parsed.defaults.iter().find(|(d, _)| *d == n) {
                        Some((_, e)) => format!("{} = {}", canon::ty(&ty), canon::expr(e)),
                        None => canon::ty(&ty),
                    };
                    (pos.line, format!("{vis}{n}:"), ty)
                })
                .collect()
        };
        let comment = comment_of(if phys.len() == 1 {
            full
        } else {
            phys[phys.len() - 1]
        });
        let has_comment_lines = phys.iter().skip(1).any(|l| comment_of(l).is_some());
        if phys.len() == 1 || (items.is_empty() && !has_comment_lines) {
            let body: Vec<String> = items
                .iter()
                .map(|(_, k, t)| {
                    if k.is_empty() {
                        t.clone()
                    } else {
                        format!("{k} {t}")
                    }
                })
                .collect();
            let t = if body.is_empty() {
                format!("{kw} {name} {{}}")
            } else {
                format!("{kw} {name} {{ {} }}", body.join(", "))
            };
            self.line(with_comment(t, comment));
            return Ok(());
        }
        let width = items
            .iter()
            .map(|(_, k, _)| display_width(k))
            .max()
            .unwrap_or(0);
        self.line(with_comment(
            format!("{kw} {name} {{"),
            comment_of(phys[0]).filter(|_| phys.len() > 1 && !phys[0].trim_end().ends_with('}')),
        ));
        let d = self.depth() + 1;
        let last = phys.len() - 1;
        for (k, l) in phys.iter().enumerate() {
            let n = no + k as u32;
            let code = strip_comment(l).trim();
            let cmt = comment_of(l);
            if k > 0 && l.trim().is_empty() {
                self.out.push(Out::Blank);
                continue;
            }
            if k > 0 && code.is_empty() {
                let inside = long
                    .iter()
                    .any(|(first, close, _)| *first < n && n < *close);
                self.out
                    .push(Out::Line(d + usize::from(inside), l.trim().to_string()));
                continue;
            }
            let closes = k == last && code.ends_with('}');
            // What the line holds, in order: the end of a long variant, its fields, and the variants that start here
            let mut here: Vec<(usize, String)> = Vec::new();
            for (first, close, fields) in &long {
                if *first < n {
                    field_lines(fields, n, d + 1, &mut here);
                    if *close == n {
                        here.push((d, "},".to_string()));
                    }
                }
            }
            for (_, key, ty) in items.iter().filter(|i| i.0 == n) {
                here.push((
                    d,
                    if key.is_empty() {
                        format!("{ty},")
                    } else {
                        format!("{key}{} {ty},", " ".repeat(width - display_width(key)))
                    },
                ));
            }
            if let Some((_, _, fields)) = long.iter().find(|(first, ..)| *first == n) {
                // Only the last variant of a line can go on to the next one
                if let Some((_, text)) = here.last_mut() {
                    let open = text.find('{').map_or(text.len(), |i| i + 1);
                    text.truncate(open);
                }
                field_lines(fields, n, d + 1, &mut here);
            }
            if here.is_empty()
                && !closes
                && k > 0
                && let Some(c) = &cmt
            {
                // The middle of an item that goes on one line (`B(` / `int, // c` / `)`)
                match self.out.last_mut() {
                    Some(Out::Line(_, last)) if comment_of(last).is_none() => {
                        last.push_str("  ");
                        last.push_str(c);
                    }
                    _ => self.out.push(Out::Line(d, c.clone())),
                }
            }
            let count = here.len();
            for (j, (d, body)) in here.into_iter().enumerate() {
                let c = if j + 1 == count && !closes && k > 0 {
                    cmt.clone()
                } else {
                    None
                };
                self.out.push(Out::Line(d, with_comment(body, c)));
            }
        }
        let d0 = self.depth();
        let close_comment = if last > 0 && strip_comment(phys[last]).trim().ends_with('}') {
            comment_of(phys[last])
        } else {
            None
        };
        self.out
            .push(Out::Line(d0, with_comment("}".to_string(), close_comment)));
        Ok(())
    }
}

/// The first line of a declaration (the comments moved out of it come before).
fn first_code(out: &mut [Out]) -> Option<&mut String> {
    out.iter_mut().find_map(|o| match o {
        Out::Line(_, t) if !t.starts_with("//") => Some(t),
        _ => None,
    })
}

/// The line of the `}` of a variant with named fields; the line of the variant for the others.
fn variant_close(jl: &Line<'_>, v: &crate::syntax::ast::VariantAst) -> u32 {
    if v.fields.as_ref().is_none_or(Vec::is_empty) {
        return v.pos.line;
    }
    let at = jl
        .text
        .char_indices()
        .map(|(i, _)| i)
        .find(|&i| jl.pos(i) == v.pos);
    at.and_then(|at| {
        let open = at + jl.text[at..].find('{')? + 1;
        crate::syntax::parser::block::matching_brace(jl.text, open)
    })
    .map_or(v.pos.line, |close| jl.pos(close).line)
}

/// A field of a variant: (line, `name:` with the spaces after it, type and default value).
type FieldLine = (u32, String, String);

/// The fields of a variant with the types aligned.
fn long_variant(v: &crate::syntax::ast::VariantAst) -> Vec<FieldLine> {
    let fields = v.fields.as_deref().unwrap_or_default();
    let names: Vec<String> = fields
        .iter()
        .map(|(n, _)| format!("{}:", canon::name(n)))
        .collect();
    let width = names.iter().map(|n| display_width(n)).max().unwrap_or(0);
    fields
        .iter()
        .zip(&v.args)
        .zip(names)
        .map(|(((n, pos), ty), name)| {
            let ty = match v.defaults.iter().find(|(d, _)| d == n) {
                Some((_, e)) => format!("{} = {}", canon::ty(ty), canon::expr(e)),
                None => canon::ty(ty),
            };
            let pad = " ".repeat(width - display_width(&name) + 1);
            (pos.line, name + &pad, ty)
        })
        .collect()
}

fn field_lines(fields: &[FieldLine], n: u32, d: usize, out: &mut Vec<(usize, String)>) {
    for (_, name, ty) in fields.iter().filter(|f| f.0 == n) {
        out.push((d, format!("{name}{ty},")));
    }
}

/// The text of a statement over several lines from the byte `from`, with its line breaks.
fn written_lines(j: &crate::syntax::parser::continuation::Joined, from: usize) -> String {
    let mut out = String::new();
    let mut last = from;
    for s in j.segs.iter().filter(|s| s.start > from) {
        out.push_str(&j.text[last..s.start]);
        out.push('\n');
        last = s.start;
    }
    out.push_str(&j.text[last..]);
    out
}

/// The standard form of an `use` tree (`a::b`, `a::{b, c}`, `a as b`). A group written over several lines has one name a
/// line.
fn import_text(code: &str) -> FResult<String> {
    let mut toks: Vec<String> = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            if c == '\n' {
                toks.push("\n".to_string());
            }
        } else if c == ':' {
            chars.next();
            chars.next();
            toks.push("::".to_string());
        } else if matches!(c, '{' | '}' | ',') {
            chars.next();
            toks.push(c.to_string());
        } else {
            let mut w = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || matches!(c, ':' | '{' | '}' | ',') {
                    break;
                }
                w.push(c);
                chars.next();
            }
            toks.push(w);
        }
    }
    // The groups that hold a line break are marked, and the line breaks are taken out
    let mut k = 0;
    let mut open: Vec<usize> = Vec::new();
    while k < toks.len() {
        match toks[k].as_str() {
            "\n" => {
                for &o in &open {
                    toks[o] = "{\n".to_string();
                }
                toks.remove(k);
                continue;
            }
            "{" => open.push(k),
            "}" => drop(open.pop()),
            _ => {}
        }
        k += 1;
    }
    let mut i = 0;
    let s = import_tree(&toks, &mut i);
    if i != toks.len() {
        return Err(FormatError::Unverified);
    }
    Ok(s)
}

fn import_tree(toks: &[String], i: &mut usize) -> String {
    if toks.get(*i).is_some_and(|t| t.starts_with('{')) {
        return import_group(toks, i);
    }
    let mut s = String::new();
    while *i < toks.len() {
        let t = toks[*i].as_str();
        match t {
            "::" => {
                *i += 1;
                s.push_str("::");
                if toks.get(*i).is_some_and(|t| t.starts_with('{')) {
                    s.push_str(&import_group(toks, i));
                    return s;
                }
            }
            "as" => {
                *i += 1;
                s.push_str(" as ");
                if let Some(a) = toks.get(*i) {
                    s.push_str(a);
                    *i += 1;
                }
                return s;
            }
            "{" | "{\n" | "}" | "," => return s,
            w => {
                s.push_str(w);
                *i += 1;
            }
        }
    }
    s
}

fn import_group(toks: &[String], i: &mut usize) -> String {
    let lines = toks[*i] == "{\n";
    *i += 1;
    let mut items = Vec::new();
    while *i < toks.len() && toks[*i] != "}" {
        if toks[*i] == "," {
            *i += 1;
            continue;
        }
        items.push(import_tree(toks, i));
    }
    *i += 1;
    if lines && !items.is_empty() {
        let items: String = items
            .iter()
            .map(|x| format!("    {},\n", x.replace('\n', "\n    ")))
            .collect();
        return format!("{{\n{items}}}");
    }
    format!("{{{}}}", items.join(", "))
}

/// A parameter of a label or `fn` in the standard form.
/// The comments of a header: those of its lines, or the one at the end of its only line.
fn head_comments(joined: Option<&Joined>, comment: Option<String>, line: u32) -> Vec<Cmt> {
    match joined {
        Some(j) => j.comments.clone(),
        None => comment
            .map(|text| Cmt {
                line,
                text,
                only: false,
            })
            .into_iter()
            .collect(),
    }
}

fn param_text(p: &crate::syntax::ast::Param) -> String {
    let m = if p.mut_ref.is_some() {
        "&mut "
    } else if p.amp.is_some() {
        "&"
    } else {
        ""
    };
    match &p.default {
        Some(d) => format!(
            "{}: {m}{} = {}",
            canon::let_name(&p.name, p.mutable),
            canon::ty(&p.ty),
            canon::expr(d)
        ),
        None => format!(
            "{}: {m}{}",
            canon::let_name(&p.name, p.mutable),
            canon::ty(&p.ty)
        ),
    }
}

/// The `where` clause written before the `{` of a declaration (` where T: C, U: D`; empty if none).
fn where_text(
    ep: &mut ExprParser<'_>,
    tps: &[crate::syntax::ast::TypeParamAst],
) -> FResult<String> {
    use crate::syntax::ast::TypeParamAst;
    let mut own: Vec<TypeParamAst> = tps
        .iter()
        .map(|t| TypeParamAst {
            constraints: Vec::new(),
            op_args: Vec::new(),
            trait_args: Vec::new(),
            default: None,
            ..t.clone()
        })
        .collect();
    syntax(crate::syntax::parser::decl::parse_where(ep, &mut own))?;
    let parts: Vec<String> = own
        .iter()
        .filter(|t| !t.constraints.is_empty())
        .map(|t| {
            let s = canon::type_params(core::slice::from_ref(t));
            s[1..s.len() - 1].to_string()
        })
        .collect();
    Ok(if parts.is_empty() {
        String::new()
    } else {
        format!(" where {}", parts.join(", "))
    })
}

/// The visibility written before a declaration, as formatted (with a space after it): `pub`, `pub(…)` in the canonical
/// form, or as written when it is not a scope.
fn vis_text(written: &str, vis: &Result<Option<VisScope>, ()>) -> String {
    match vis {
        Ok(scope) => VisScope::text_of(scope.as_ref()) + " ",
        Err(()) => written.trim_end_matches([' ', '\t']).to_string() + " ",
    }
}

impl<'a> Formatter<'a> {
    /// An attribute line (`#[deprecated(…)]`) in its standard form; `None` when the line is not one.
    fn attr_out(&mut self, raw: &str, no: u32, off: usize) -> Option<FResult<()>> {
        let t = &raw[off..];
        let invariant = t.strip_prefix("#![").is_some_and(|i| {
            crate::syntax::expr::first_word(i.trim_start_matches([' ', '\t'])) == "invariant"
        });
        let name = if invariant {
            "invariant"
        } else {
            crate::syntax::parser::attrs::attr_name(t)?
        };
        if matches!(name, "requires" | "ensures" | "invariant") {
            return Some(
                match crate::syntax::parser::attrs::parse_cond(raw, no, off, name) {
                    Ok(c) => {
                        let open = if invariant { "#![" } else { "#[" };
                        let head = match &c.expr {
                            crate::syntax::ast::Expr::Lambda(l) if name == "ensures" => {
                                format!("|{}| ", l.params[0].name)
                            }
                            _ => String::new(),
                        };
                        let text = format!("{open}{name}({head}{})]", c.text);
                        self.line(with_comment(text, comment_of(raw)));
                        Ok(())
                    }
                    Err(_) => Err(FormatError::Unverified),
                },
            );
        }
        let body = strip_comment(raw)[off..].trim_end();
        let pos = Pos {
            line: no,
            col: off as u32,
        };
        Some(match crate::syntax::parser::attrs::parse_attr(body, pos) {
            Ok(a) => {
                let text = crate::syntax::parser::attrs::attr_text(&a);
                self.line(with_comment(text, comment_of(raw)));
                Ok(())
            }
            Err(_) => Err(FormatError::Unverified),
        })
    }
}
