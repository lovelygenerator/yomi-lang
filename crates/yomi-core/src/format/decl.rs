//! The formatter: declarations.

use super::*;

impl<'a> Formatter<'a> {
    /// A line outside labels: a declaration.
    pub(super) fn top_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        if let Some(n) = crate::syntax::parser::decl_private_prefix(&raw[off..]) {
            let first = self.out.len();
            self.top_line(raw, no, off + n)?;
            if let Some(Out::Line(_, t)) = self.out[first..]
                .iter_mut()
                .find(|o| matches!(o, Out::Line(..)))
            {
                t.insert_str(0, "private ");
            }
            return Ok(());
        }
        if let Some(n) = crate::syntax::parser::decl_infix_prefix(&raw[off..]) {
            let first = self.out.len();
            self.top_line(raw, no, off + n)?;
            if let Some(Out::Line(_, t)) = self.out[first..]
                .iter_mut()
                .find(|o| matches!(o, Out::Line(..)))
            {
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
        let joined = if matches!(word, "save" | "persistent") || constant {
            syntax(self.p.join_statement(raw, no, off, off))?
        } else {
            None
        };
        let joined = if constant || matches!(word, "save" | "persistent") {
            match self.flows_of(raw, no, off, joined) {
                Some((j, _)) => j,
                None => {
                    self.keep_lines(no as usize - 1, off);
                    return Ok(());
                }
            }
        } else {
            joined
        };
        let mut comment = comment_of(self.p.lines[self.p.i - 1]);
        // The groups of brackets over several lines are laid out as in statements (8.5a)
        let mut marked = String::new();
        let mut pair = None;
        if let Some(j) = &joined
            && let Some(l) = super::layout::Layout::new(j, false)
        {
            let (m, used) = l.marked_text();
            marked = m;
            comment = None;
            pair = Some((l, used));
        }
        let line = match (&joined, &pair) {
            (Some(_), Some(_)) => Line::new(&marked, no),
            (Some(j), None) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
            _ => Line::new(raw, no),
        };
        self.layout = pair;
        match word {
            _ if constant => {
                let mut ep = ExprParser::new(&line, off + "const".len());
                let (name, _) = syntax(ep.expect_name())?;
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
            "use" => {
                let code = strip_comment(raw).trim();
                let text = import_text(&code["use".len()..])?;
                self.line(with_comment(format!("use {text}"), comment));
            }
            "identity" => {
                let mut ep = ExprParser::new(&line, off + "identity".len());
                let (name, _) = syntax(ep.expect_name())?;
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
            "label" | "fn" => self.label_header(&line, off, word == "fn", comment)?,
            "struct" | "enum" => self.type_decl(raw, no, off, word == "enum")?,
            "trait" => {
                let mut ep = ExprParser::new(&line, off + "trait".len());
                let (name, _) = syntax(ep.expect_name())?;
                syntax(ep.expect_char('{'))?;
                syntax(ep.expect_end())?;
                self.line(with_comment(format!("trait {name} {{"), comment));
                self.ctx.push(Ctx::Members);
            }
            "impl" => {
                let mut ep = ExprParser::new(&line, off + "impl".len());
                syntax(ep.skip_ws())?;
                let tps = if ep.peek() == Some('<') {
                    syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?
                } else {
                    Vec::new()
                };
                let (mut tr, _) = syntax(ep.expect_name())?;
                syntax(ep.path_tail(&mut tr))?;
                syntax(ep.skip_ws())?;
                if ep.peek() == Some('<') {
                    ep.bump();
                    let arg = syntax(parse_type(&mut ep))?;
                    syntax(ep.skip_ws())?;
                    syntax(ep.expect_char('>'))?;
                    tr = format!("{tr}<{}>", canon::ty(&arg));
                }
                match syntax(ep.ident())? {
                    Some((w, _)) if w == "for" => {}
                    _ => return Err(FormatError::Unverified),
                }
                let target = syntax(parse_type(&mut ep))?;
                syntax(ep.expect_char('{'))?;
                syntax(ep.expect_end())?;
                self.line(with_comment(
                    format!(
                        "impl{} {tr} for {} {{",
                        canon::type_params(&tps),
                        canon::ty(&target)
                    ),
                    comment,
                ));
                self.ctx.push(Ctx::Members);
            }
            _ => return Err(FormatError::Unverified),
        }
        Ok(())
    }

    /// A line among the methods of a `trait` or `impl`: a method header, or the closing `}`.
    pub(super) fn member_line(&mut self, raw: &'a str, no: u32, off: usize) -> FResult<()> {
        let t = &raw[off..];
        if t.starts_with('}') {
            return self.close_line(raw, no, off);
        }
        let comment = comment_of(raw);
        let line = Line::new(raw, no);
        if first_word(t) == "type" {
            let mut ep = ExprParser::new(&line, off + "type".len());
            match syntax(ep.ident())? {
                Some((w, _)) if w == "Output" => {}
                _ => return Err(FormatError::Unverified),
            }
            syntax(ep.skip_ws())?;
            syntax(ep.expect_char('='))?;
            let ty = syntax(parse_type(&mut ep))?;
            syntax(ep.expect_end())?;
            self.line(with_comment(
                format!("type Output = {}", canon::ty(&ty)),
                comment,
            ));
            return Ok(());
        }
        if first_word(t) != "fn" {
            return Err(FormatError::Unverified);
        }
        let mut ep = ExprParser::new(&line, off + "fn".len());
        let (name, _) = syntax(ep.expect_name())?;
        syntax(ep.expect_char('('))?;
        let self_mut = syntax(ep.mut_ref_prefix())?.is_some();
        syntax(ep.skip_ws())?;
        match syntax(ep.ident())? {
            Some((w, _)) if w == "self" => {}
            _ => return Err(FormatError::Unverified),
        }
        syntax(ep.skip_ws())?;
        let params = if ep.peek() == Some(',') {
            ep.bump();
            syntax(parse_params(&mut ep))?
        } else {
            syntax(ep.expect_char(')'))?;
            Vec::new()
        };
        syntax(ep.skip_ws())?;
        let mut ret = None;
        if ep.rest().starts_with("->") {
            ep.pos += 2;
            ret = Some(syntax(parse_type(&mut ep))?);
        }
        syntax(ep.skip_ws())?;
        let body = ep.peek() == Some('{');
        if body {
            ep.bump();
        }
        syntax(ep.expect_end())?;
        let mut ps = vec![if self_mut { "&mut self" } else { "self" }.to_string()];
        ps.extend(params.iter().map(param_text));
        let mut text = format!("fn {name}({})", ps.join(", "));
        if let Some(r) = &ret {
            text.push_str(&format!(" -> {}", canon::ty(r)));
        }
        if body {
            text.push_str(" {");
        }
        self.line(with_comment(text, comment));
        if body {
            self.ctx.push(Ctx::Block);
        }
        Ok(())
    }

    fn label_header(
        &mut self,
        line: &Line<'_>,
        off: usize,
        is_fn: bool,
        comment: Option<String>,
    ) -> FResult<()> {
        let kw = if is_fn { "fn" } else { "label" };
        let mut ep = ExprParser::new(line, off + kw.len());
        let (name, _) = syntax(ep.expect_name())?;
        let mut params = Vec::new();
        let mut ret = None;
        let mut yields: Option<Vec<TyName>> = None;
        let mut parens = is_fn;
        syntax(ep.skip_ws())?;
        let mut type_params = Vec::new();
        if is_fn && ep.peek() == Some('<') {
            type_params = syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?;
        }
        if is_fn {
            syntax(ep.expect_char('('))?;
        }
        if is_fn || ep.peek() == Some('(') {
            if !is_fn {
                ep.bump();
            }
            parens = true;
            params = syntax(parse_params(&mut ep))?;
            syntax(ep.skip_ws())?;
            if ep.rest().starts_with("->") {
                ep.pos += 2;
                ret = Some(syntax(parse_type(&mut ep))?);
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
        syntax(ep.expect_char('{'))?;
        let mut text = format!("{kw} {name}{}", canon::type_params(&type_params));
        if parens && (is_fn || !params.is_empty() || ret.is_some() || yields.is_some()) {
            let ps: Vec<String> = params.iter().map(param_text).collect();
            text.push_str(&format!("({})", ps.join(", ")));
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
        }
        text.push_str(" {");
        self.line(with_comment(text, comment));
        self.ctx.push(Ctx::Block);
        Ok(())
    }

    /// A `struct` or `enum`. One line stays one line. Over several lines, each field or variant gets a line, and the
    /// types of the fields of a `struct` are aligned (8.5, 8.6).
    fn type_decl(&mut self, raw: &'a str, no: u32, off: usize, is_enum: bool) -> FResult<()> {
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
        syntax(ep.skip_ws())?;
        let tps = if ep.peek() == Some('<') {
            syntax(crate::syntax::parser::decl::parse_type_params(&mut ep))?
        } else {
            Vec::new()
        };
        let name = format!("{name}{}", canon::type_params(&tps));
        syntax(ep.expect_char('{'))?;
        // The items: (line number, text without the separator, width of the name part for a struct)
        let items: Vec<(u32, String, String)> = if is_enum {
            syntax(parse_variants(&mut ep))?
                .into_iter()
                .map(|v| {
                    let t = if v.args.is_empty() {
                        v.name.clone()
                    } else {
                        let a: Vec<String> = v.args.iter().map(canon::ty).collect();
                        format!("{}({})", v.name, a.join(", "))
                    };
                    (v.pos.line, String::new(), t)
                })
                .collect()
        } else {
            syntax(parse_fields(&mut ep))?
                .into_iter()
                .map(|(n, pos, ty)| (pos.line, format!("{n}:"), canon::ty(&ty)))
                .collect()
        };
        let comment = comment_of(phys[phys.len() - 1]);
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
                self.out.push(Out::Line(d, l.trim().to_string()));
                continue;
            }
            let here: Vec<&(u32, String, String)> = items.iter().filter(|i| i.0 == n).collect();
            let closes = k == last && code.ends_with('}');
            for (j, (_, key, ty)) in here.iter().enumerate() {
                let body = if key.is_empty() {
                    format!("{ty},")
                } else {
                    format!("{key}{} {ty},", " ".repeat(width - display_width(key)))
                };
                let c = if j + 1 == here.len() && !closes && k > 0 {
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

/// The standard form of an `use` tree (`a::b`, `a::{b, c}`, `a as b`).
fn import_text(code: &str) -> FResult<String> {
    let mut toks: Vec<String> = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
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
    let mut i = 0;
    let s = import_tree(&toks, &mut i);
    if i != toks.len() {
        return Err(FormatError::Unverified);
    }
    Ok(s)
}

fn import_tree(toks: &[String], i: &mut usize) -> String {
    if toks.get(*i).map(String::as_str) == Some("{") {
        return import_group(toks, i);
    }
    let mut s = String::new();
    while *i < toks.len() {
        let t = toks[*i].as_str();
        match t {
            "::" => {
                *i += 1;
                s.push_str("::");
                if toks.get(*i).map(String::as_str) == Some("{") {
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
            "{" | "}" | "," => return s,
            w => {
                s.push_str(w);
                *i += 1;
            }
        }
    }
    s
}

fn import_group(toks: &[String], i: &mut usize) -> String {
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
    format!("{{{}}}", items.join(", "))
}

/// A parameter of a label or `fn` in the standard form.
fn param_text(p: &crate::syntax::ast::Param) -> String {
    let m = if p.mut_ref.is_some() { "&mut " } else { "" };
    match &p.default {
        Some(d) => format!("{}: {m}{} = {}", p.name, canon::ty(&p.ty), canon::expr(d)),
        None => format!("{}: {m}{}", p.name, canon::ty(&p.ty)),
    }
}
