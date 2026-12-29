//! Expression parsing: struct, map, list, number and string literals.

use super::*;

impl<'a> ExprParser<'a> {
    /// Reads the fields of a struct literal (and the `..base` at its end) and `}` from after `{`.
    pub(super) fn parse_struct_fields(&mut self) -> PResult<(Vec<FieldInit>, Option<Box<Expr>>)> {
        let mut fields = Vec::new();
        let mut base = None;
        self.skip_ws()?;
        if self.peek() == Some('}') {
            self.bump();
            return Ok((fields, base));
        }
        let budget = self.budget;
        loop {
            self.budget = budget;
            if self.rest().starts_with("..") {
                if self.rest()[2..].trim_start().starts_with('}') {
                    base = Some(self.bare_rest());
                    break;
                }
                self.pos += 2;
                base = Some(Box::new(self.parse_expr()?));
                // `..base` is the last part (a `,` may follow it)
                self.eat(",")?;
                break;
            }
            let (name, pos) = self.expect_field_name()?;
            let raw = self.raw_ident;
            self.skip_ws()?;
            if matches!(self.peek(), Some(',' | '}')) {
                // The short form takes the value of the variable of the field's name
                if is_reserved(&name) && !raw {
                    return unexpected(&name, pos);
                }
                let value = Expr::Name(name.clone(), pos);
                fields.push(FieldInit {
                    name,
                    pos,
                    value,
                    short: true,
                });
            } else {
                self.expect_char(':')?;
                let value = self.parse_expr()?;
                fields.push(FieldInit {
                    name,
                    pos,
                    value,
                    short: false,
                });
            }
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
                self.skip_ws()?;
                // A trailing `,` is allowed
                if self.peek() == Some('}') {
                    break;
                }
            } else {
                break;
            }
        }
        self.budget = budget;
        self.expect_char('}')?;
        Ok((fields, base))
    }

    /// Reads a bare `..` at the end of a struct literal (it fills the fields not written with their declared defaults) and
    /// returns its marker ([`Expr::Default`]). Kept off the recursive path of expressions (the marker is large).
    #[inline(never)]
    fn bare_rest(&mut self) -> Box<Expr> {
        let at = self.here();
        self.pos += 2;
        Box::new(Expr::Default(crate::value::Value::Unit, at))
    }

    /// If `{` follows a type name, reads a struct literal (not inside header expressions). When the contents can only be
    /// the items of a block argument (`f { a; b }`, `f { x => … }`, `f { g(1) }`, or a block read line by line), reads a
    /// call written without `( )` instead. Which of the two `Name { x }` is, is decided by what the name refers to when
    /// compiling.
    pub(super) fn try_struct_literal(&mut self, ty: TypeRef, start: Pos) -> PResult<Option<Expr>> {
        if self.no_struct {
            return Ok(None);
        }
        self.skip_ws()?;
        if self.peek() != Some('{') && self.peek() != Some(BLOCK_MARK) {
            return Ok(None);
        }
        // The limits are checked first, so that nothing more is read beyond them
        self.node(start)?;
        self.nest_in(start)?;
        if self.brace_is_block() {
            self.nest -= 1;
            self.budget += 1;
            return self.bare_call(ty, start);
        }
        self.bump();
        let saved = core::mem::replace(&mut self.no_struct, false);
        let parsed = self.parse_struct_fields();
        self.no_struct = saved;
        self.nest -= 1;
        let (fields, base) = parsed?;
        Ok(Some(Expr::StructLit(ty, fields, base, start)))
    }

    /// At `{` (or the mark of a block read line by line) after a name: whether the contents are the items of a block
    /// argument rather than the fields of a struct literal. Fields are empty, or start with `..`, or with a name followed by
    /// `:`, `,` or `}`; `;` or `=>` outside brackets makes a block.
    pub(crate) fn brace_is_block(&self) -> bool {
        brace_is_block(self.rest())
    }

    /// `Name` followed by a block argument: a call written without `( )`.
    #[inline(never)]
    fn bare_call(&mut self, ty: TypeRef, start: Pos) -> PResult<Option<Expr>> {
        let Some(b) = self.bare_block_arg(ty.written())? else {
            return Ok(None);
        };
        let spans = Box::new(CallSpans {
            args: Vec::new(),
            end: start,
            at: true,
        });
        Ok(Some(match ty.module {
            Some((m, _)) => Expr::QueryCall(m, ty.name, vec![b], start, spans),
            None => Expr::Call(ty.name, vec![b], start, spans),
        }))
    }

    /// Reads the `key: value` entries of a `map` literal and `}` from after `{` (a trailing `,` is allowed).
    pub(super) fn parse_map_entries(&mut self) -> PResult<Vec<(Expr, Expr)>> {
        let mut entries = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some('}') {
            self.bump();
            return Ok(entries);
        }
        let budget = self.budget;
        loop {
            let key = self.parse_expr()?;
            self.budget = budget;
            self.expect_char(':')?;
            let value = self.parse_expr()?;
            self.budget = budget;
            entries.push((key, value));
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
                self.skip_ws()?;
                if self.peek() == Some('}') {
                    break;
                }
            } else {
                break;
            }
        }
        self.expect_char('}')?;
        Ok(entries)
    }

    /// Reads the elements of a list and `]` from after `[`.
    pub(super) fn parse_list_items(&mut self) -> PResult<Vec<Expr>> {
        let mut items = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some(']') {
            self.bump();
            return Ok(items);
        }
        let budget = self.budget;
        loop {
            items.push(self.parse_expr()?);
            self.budget = budget;
            self.skip_ws()?;
            if self.peek() == Some(',') {
                self.bump();
                self.skip_ws()?;
                // A trailing `,` is allowed
                if self.peek() == Some(']') {
                    break;
                }
            } else {
                break;
            }
        }
        self.expect_char(']')?;
        Ok(items)
    }

    pub(super) fn parse_number(&mut self) -> PResult<Expr> {
        let start = self.pos;
        let pos = self.here();
        if let Some(radix) = match self.rest().get(..2) {
            Some("0x") => Some(16),
            Some("0o") => Some(8),
            Some("0b") => Some(2),
            _ => None,
        } {
            return self.parse_radix_number(start, pos, radix);
        }
        self.skip_digits();
        let mut float = false;
        if self.peek() == Some('.')
            && self.rest()[1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        {
            self.bump();
            self.skip_digits();
            float = true;
        }
        let mut exponent = false;
        if self.exponent_follows() {
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            self.skip_digits();
            float = true;
            exponent = true;
        }
        let number_end = self.pos;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            self.bump();
        }
        let text = &self.line.text[start..self.pos];
        let suffix = &self.line.text[number_end..self.pos];
        let invalid = || {
            err(
                DiagCode::InvalidNumber,
                vec![("text", DiagArg::Str(text.to_string()))],
                pos,
            )
        };
        // `_` may come right before a suffix (`1_i64`), but not at the edges of the parts (`1_.5`, `1.5_`, `1_e3`)
        let number = &self.line.text[start..number_end];
        let number = if suffix.is_empty() {
            number
        } else {
            number.strip_suffix('_').unwrap_or(number)
        };
        let fx = suffix == "fx";
        let float = match suffix {
            "" => float,
            "fx" => true,
            "i64" if !float => false,
            "f64" => true,
            _ => return invalid(),
        };
        if number.ends_with('_')
            || number.contains("_.")
            || number.contains("_e")
            || number.contains("_E")
        {
            return invalid();
        }
        let digits: String = number.chars().filter(|c| *c != '_').collect();
        if fx {
            let bits = plain_decimal(&digits).and_then(|plain| {
                crate::value::fixed::decimal_bits(&plain)
                    .map(|b| (b, crate::value::fixed::decimal_exact(&plain)))
            });
            return Ok(Expr::Fixed(
                bits,
                pos,
                crate::syntax::ast::IntText(Some(text.into())),
            ));
        }
        if float {
            let as_fixed = |digits: &str| {
                plain_decimal(digits).and_then(|plain| {
                    crate::value::fixed::decimal_bits(&plain)
                        .map(|b| (b, crate::value::fixed::decimal_exact(&plain)))
                })
            };
            return match digits.parse::<f64>().ok().and_then(finite_float) {
                Some(x) => {
                    let fixed = as_fixed(&digits);
                    // The shortest text of the `float` can be another `fixed` when there are many digits
                    let keep = exponent
                        || !suffix.is_empty()
                        || as_fixed(&crate::value::float_text(x)) != fixed;
                    let written = keep.then(|| text.into());
                    Ok(Expr::Float(
                        x,
                        fixed,
                        pos,
                        crate::syntax::ast::IntText(written),
                    ))
                }
                None => invalid(),
            };
        }
        match digits.parse::<i64>() {
            Ok(n) => {
                // The standard form drops the leading `0`s (and the `_`s among them)
                let shown = self.line.text[start..number_end].trim_start_matches(['0', '_']);
                let shown = if shown.is_empty() || shown.starts_with('_') {
                    format!("0{shown}{suffix}")
                } else {
                    format!("{shown}{suffix}")
                };
                Ok(Expr::Int(
                    n,
                    pos,
                    crate::syntax::ast::IntText(Some(shown.into())),
                ))
            }
            Err(_) => invalid(),
        }
    }

    /// Reads a `char` literal (`'a'`, `'\n'`; the parser is at its `'`, and [`crate::syntax::parser::char_literal_end`]
    /// has found its end).
    pub(crate) fn parse_char_literal(&mut self) -> PResult<(char, Pos)> {
        let pos = self.here();
        self.bump(); // '
        let at = self.here();
        let c = match self.bump() {
            Some('\\') => self.escape(at)?,
            Some(c) => c,
            None => return unexpected_char(None, at),
        };
        self.expect_char('\'')?;
        Ok((c, pos))
    }

    /// Reads the escape after `\` (at `at`) of a string literal and returns its character.
    fn escape(&mut self, at: Pos) -> PResult<char> {
        let from = self.pos;
        let c = match self.bump() {
            Some('"') => '"',
            Some('\\') => '\\',
            Some('$') => '$',
            Some('\'') => '\'',
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('0') => '\0',
            Some('x') => {
                let hex = self.rest().get(..2).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) if b <= 0x7F && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
                        self.pos += 2;
                        char::from(b)
                    }
                    _ => {
                        self.pos += hex.bytes().take_while(u8::is_ascii_hexdigit).count();
                        return self.invalid_escape(from, at);
                    }
                }
            }
            Some('u') if self.peek() == Some('{') => {
                let body = &self.rest()[1..];
                let Some(close) = body.find('}') else {
                    return self.invalid_escape(from, at);
                };
                let hex = &body[..close];
                let c = (!hex.is_empty()
                    && hex.len() <= 6
                    && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32))
                .flatten();
                match c {
                    Some(c) => {
                        self.pos += close + 2;
                        c
                    }
                    None => {
                        self.pos += close + 2;
                        return self.invalid_escape(from, at);
                    }
                }
            }
            Some(_) => return self.invalid_escape(from, at),
            None => return err(DiagCode::UnterminatedString, vec![], at),
        };
        Ok(c)
    }

    fn invalid_escape<T>(&self, from: usize, at: Pos) -> PResult<T> {
        let found: String = self.line.text[from..]
            .chars()
            .take(
                self.line.text[from..self.pos.max(from)]
                    .chars()
                    .count()
                    .clamp(1, 10),
            )
            .collect();
        err(
            DiagCode::InvalidEscape,
            vec![("found", DiagArg::Str(format!("\\{found}")))],
            at,
        )
    }

    /// Whether a raw string literal (`r"…"`, `r#"…"#`) starts here.
    pub(super) fn raw_string_follows(&self) -> bool {
        self.rest()
            .strip_prefix('r')
            .is_some_and(|r| r.trim_start_matches('#').starts_with('"'))
    }

    /// Reads a raw string literal (`r"…"`, `r#"…"#`): no escapes and no `${}`.
    #[inline(never)]
    pub(super) fn parse_raw_string(&mut self) -> PResult<Expr> {
        let pos = self.here();
        let start = self.pos;
        self.bump(); // r
        let hashes = self.rest().len() - self.rest().trim_start_matches('#').len();
        self.pos += hashes + 1;
        let close = format!("\"{}", "#".repeat(hashes));
        let Some(end) = self.rest().find(&close) else {
            return err(DiagCode::UnterminatedString, vec![], pos);
        };
        let body_from = self.pos;
        let text = self.line.text[body_from..body_from + end].to_string();
        let mut loc = TextLoc::default();
        for (count, (i, _)) in text.char_indices().enumerate() {
            loc.push(count as u32, self.line.pos(body_from + i), 0);
        }
        self.pos = body_from + end + close.len();
        let written = self.line.text[start..self.pos].to_string();
        Ok(Expr::Str(vec![StrPart::Text(text, written, loc)], pos))
    }

    fn skip_digits(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
            self.bump();
        }
    }

    /// Whether an exponent (`e3`, `E+10`, `e-3`) starts here.
    fn exponent_follows(&self) -> bool {
        let r = self.rest();
        let Some(after) = r.strip_prefix(['e', 'E']) else {
            return false;
        };
        after
            .strip_prefix(['+', '-'])
            .unwrap_or(after)
            .starts_with(|c: char| c.is_ascii_digit())
    }

    /// Reads `0x…`, `0o…` or `0b…` (from `start`, at `0`).
    fn parse_radix_number(&mut self, start: usize, pos: Pos, radix: u32) -> PResult<Expr> {
        self.pos += 2;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.bump();
            } else {
                break;
            }
        }
        let text = &self.line.text[start..self.pos];
        // A suffix starts at the first character that is not a digit of the radix (`0xFFi64`)
        let body_end = text[2..]
            .find(|c: char| c != '_' && !c.is_digit(radix))
            .map_or(text.len(), |i| i + 2);
        let (body, suffix) = (&text[2..body_end], &text[body_end..]);
        let body = match suffix {
            "" => body,
            "i64" => body.strip_suffix('_').unwrap_or(body),
            _ => "_",
        };
        let digits: String = body.chars().filter(|c| *c != '_').collect();
        let n = (!digits.is_empty() && !body.ends_with('_'))
            .then(|| i64::from_str_radix(&digits, radix).ok())
            .flatten();
        match n {
            Some(n) => {
                let shown = format!(
                    "{}{}{suffix}",
                    &text[..2],
                    text[2..body_end].to_ascii_uppercase()
                );
                Ok(Expr::Int(
                    n,
                    pos,
                    crate::syntax::ast::IntText(Some(shown.into())),
                ))
            }
            None => err(
                DiagCode::InvalidNumber,
                vec![("text", DiagArg::Str(text.to_string()))],
                pos,
            ),
        }
    }

    pub(super) fn parse_string(&mut self) -> PResult<Expr> {
        let pos = self.here();
        self.bump(); // "
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut written = String::new();
        let mut loc = TextLoc::default();
        let mut count = 0u32;
        loop {
            let at = self.here();
            match self.bump() {
                None => return err(DiagCode::UnterminatedString, vec![], pos),
                Some('"') => break,
                // `\` at the end of a line: the newline and the spaces at the start of the next line are not in the string
                Some('\\') if matches!(self.peek(), Some('\n' | '\r')) => {
                    let from = self.pos;
                    while self.peek().is_some_and(char::is_whitespace) {
                        self.bump();
                    }
                    written.push('\\');
                    written.push_str(&self.line.text[from..self.pos]);
                }
                Some('\\') => {
                    let from = self.pos;
                    let c = self.escape(at)?;
                    written.push('\\');
                    written.push_str(&self.line.text[from..self.pos]);
                    text.push(c);
                    let width = 1 + self.line.text[from..self.pos].chars().count() as u32;
                    loc.push(count, at, width);
                    count += 1;
                }
                Some('$') if self.peek() == Some('{') => {
                    self.bump();
                    if !text.is_empty() {
                        parts.push(StrPart::Text(
                            core::mem::take(&mut text),
                            core::mem::take(&mut written),
                            core::mem::take(&mut loc),
                        ));
                        count = 0;
                    }
                    self.node(at)?;
                    self.nest_in(at)?;
                    let e = self.parse_expr();
                    self.nest -= 1;
                    let e = e?;
                    self.expect_char('}')?;
                    parts.push(StrPart::Interp(e, InterpLoc(at, self.here())));
                }
                Some(c) => {
                    text.push(c);
                    written.push(c);
                    loc.push(count, at, 0);
                    count += 1;
                }
            }
        }
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text, written, loc));
        }
        Ok(Expr::Str(parts, pos))
    }
}

/// [`ExprParser::brace_is_block`] for a text `r` that starts at the `{`.
#[inline(never)]
pub(crate) fn brace_is_block(r: &str) -> bool {
    if r.starts_with(BLOCK_MARK) {
        return true;
    }
    let inner = &r[1..];
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    let mut skip = 0;
    for (i, c) in inner.char_indices() {
        if i < skip {
            continue;
        }
        if in_str {
            match c {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => match crate::syntax::parser::raw_string_end(inner, i) {
                Some(end) => skip = end,
                None => in_str = true,
            },
            '\'' => {
                if let Some(end) = crate::syntax::parser::char_literal_end(inner, i) {
                    skip = end;
                }
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '}' if depth == 0 => break,
            '}' => depth -= 1,
            ';' if depth == 0 => return true,
            '=' if depth == 0 && inner[i..].starts_with("=>") => return true,
            _ => {}
        }
    }
    let first = inner.trim_start_matches([' ', '\t']);
    if first.starts_with('}') || first.starts_with("..") {
        return false;
    }
    let word = first_word(first);
    // A block argument that the formatter replaced by its marker (`{ __yf0__ }`, see `format::flow`)
    if word.is_empty() || word == "let" || (word.starts_with("__yf") && word.ends_with("__")) {
        return true;
    }
    let after = first[word.len()..].trim_start_matches([' ', '\t']);
    !((after.starts_with(':') && !after.starts_with("::"))
        || after.starts_with(',')
        || after.starts_with('}'))
}

/// The unsigned decimal `digits` (`1.5e-3`) without its exponent (`0.0015`), or `None` if the exponent is too large to
/// matter for `fixed`.
fn plain_decimal(digits: &str) -> Option<String> {
    let Some((mantissa, exp)) = digits.split_once(['e', 'E']) else {
        return Some(digits.to_string());
    };
    let exp: i32 = exp.parse().ok().filter(|e: &i32| e.abs() <= 400)?;
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all = format!("{int}{frac}");
    let point = i32::try_from(int.len()).ok()? + exp;
    let s = if point <= 0 {
        format!("0.{}{all}", "0".repeat(usize::try_from(-point).ok()?))
    } else if usize::try_from(point).ok()? >= all.len() {
        format!(
            "{all}{}",
            "0".repeat(usize::try_from(point).ok()? - all.len())
        )
    } else {
        let (a, b) = all.split_at(usize::try_from(point).ok()?);
        format!("{a}.{b}")
    };
    Some(s)
}
