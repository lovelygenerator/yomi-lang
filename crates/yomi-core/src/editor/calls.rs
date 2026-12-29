//! Queries on calls: signature help and inlay hints. Calls are found in the text of one line (a call that continues on
//! the next line is not seen).

use super::*;

/// A position in the text: line and character index (both 0-based).
pub(super) type At = (usize, usize);

/// A call found in the text.
pub(super) struct Call {
    pub(super) callee: String,
    /// The start and end of each argument (trimmed; empty ones are kept to count the position).
    pub(super) args: Vec<(At, At)>,
    /// Where the `(` is.
    pub(super) open: At,
    /// Where the `)` is, once the call is closed.
    pub(super) close: Option<At>,
    arg_start: At,
    open_line: usize,
}

/// How many lines after its `(` a call may continue.
const CALL_LINES: usize = 12;

/// Finds the calls in `lines`, and the indexes of those still open at the end. Only calls whose callee `known` accepts are
/// calls; the others (and the brackets inside the calls) are tracked only to find where the calls end. Outside a call,
/// nothing continues to the next line, so a stray `(` in a text line does not swallow the lines after it.
pub(super) fn scan_calls(
    lines: &[Vec<char>],
    known: &dyn Fn(&str) -> bool,
) -> (Vec<Call>, Vec<usize>) {
    #[derive(Clone, Copy)]
    enum Frame {
        Call(usize),
        Group(char),
    }
    let mut calls: Vec<Call> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let part = |c: char| is_name_char(c) || c == '.' || c == ':' || c == '@';
    let finish = |call: &mut Call, end: At| {
        let (mut sl, mut sc) = call.arg_start;
        let (mut el, mut ec) = end;
        loop {
            if (sl, sc) >= (el, ec) {
                break;
            }
            match lines[sl].get(sc) {
                Some(c) if !c.is_whitespace() => break,
                Some(_) => sc += 1,
                None => {
                    sl += 1;
                    sc = 0;
                }
            }
        }
        while (sl, sc) < (el, ec) {
            if ec == 0 {
                el -= 1;
                ec = lines[el].len();
            } else if lines[el][ec - 1].is_whitespace() {
                ec -= 1;
            } else {
                break;
            }
        }
        call.args
            .push(((sl, sc), (el, ec.max(if el == sl { sc } else { 0 }))));
    };
    for (l, chars) in lines.iter().enumerate() {
        if !stack.iter().any(|f| matches!(f, Frame::Call(_))) {
            stack.clear();
        }
        if let Some(Frame::Call(c)) = stack.iter().find(|f| matches!(f, Frame::Call(_)))
            && l - calls[*c].open_line > CALL_LINES
        {
            stack.clear();
        }
        let mut i = 0;
        while i < chars.len() {
            let in_call = stack.iter().any(|f| matches!(f, Frame::Call(_)));
            match chars[i] {
                '\'' if let Some(n) = crate::syntax::parser::char_literal_len(chars, i) => {
                    i += n;
                    continue;
                }
                '"' => {
                    i += 1;
                    while i < chars.len() && chars[i] != '"' {
                        if chars[i] == '\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
                '/' if chars.get(i + 1) == Some(&'/') => break,
                '(' => {
                    let start = (0..i)
                        .rev()
                        .take_while(|&k| part(chars[k]))
                        .last()
                        .unwrap_or(i);
                    let callee: String = chars[start..i].iter().collect();
                    let before: String = chars[..start].iter().collect();
                    let before = before.trim_end();
                    let declaration = before.ends_with("fn") || before.ends_with("label");
                    if !callee.is_empty()
                        && !is_reserved(callee.trim_start_matches('@'))
                        && !declaration
                        && known(&callee)
                    {
                        calls.push(Call {
                            callee,
                            args: Vec::new(),
                            open: (l, i),
                            close: None,
                            arg_start: (l, i + 1),
                            open_line: l,
                        });
                        stack.push(Frame::Call(calls.len() - 1));
                    } else if in_call {
                        stack.push(Frame::Group('('));
                    }
                }
                '[' | '{' if in_call => stack.push(Frame::Group(chars[i])),
                ',' => {
                    if let Some(Frame::Call(c)) = stack.last() {
                        finish(&mut calls[*c], (l, i));
                        calls[*c].arg_start = (l, i + 1);
                    }
                }
                ')' => match stack.last() {
                    Some(Frame::Call(c)) => {
                        let c = *c;
                        stack.pop();
                        calls[c].close = Some((l, i));
                        finish(&mut calls[c], (l, i));
                        if calls[c].args.len() == 1 && calls[c].args[0].0 == calls[c].args[0].1 {
                            calls[c].args.clear();
                        }
                    }
                    Some(Frame::Group('(')) => {
                        stack.pop();
                    }
                    _ => {}
                },
                ']' if matches!(stack.last(), Some(Frame::Group('['))) => {
                    stack.pop();
                }
                '}' if matches!(stack.last(), Some(Frame::Group('{'))) => {
                    stack.pop();
                }
                _ => {}
            }
            i += 1;
        }
    }
    let open: Vec<usize> = stack
        .iter()
        .filter_map(|f| match f {
            Frame::Call(c) => Some(*c),
            Frame::Group(_) => None,
        })
        .collect();
    let end = (
        lines.len().saturating_sub(1),
        lines.last().map_or(0, Vec::len),
    );
    for &c in &open {
        finish(&mut calls[c], end);
        if calls[c].args.len() == 1 && calls[c].args[0].0 == calls[c].args[0].1 {
            calls[c].args.clear();
        }
    }
    (calls, open)
}

/// What a callee is called with.
struct Signature {
    label: String,
    params: Vec<String>,
    doc: Option<String>,
}

impl Signature {
    /// The name of the parameter (without the type).
    fn param_name(&self, i: usize) -> Option<&str> {
        self.params
            .get(i)
            .map(|p| p.split(':').next().unwrap_or(p).trim())
    }
}

impl Workspace {
    /// The signature of the function or command called as `callee` from `module`.
    fn signature_of(&self, module: &str, callee: &str) -> Option<Signature> {
        let snap = self.snapshot.as_ref()?;
        let plain = callee.strip_prefix('@').unwrap_or(callee);
        let (prefix, name) = match plain.rsplit_once("::") {
            Some((p, n)) => (Some(p), n),
            None => (None, plain),
        };
        let function = snap.analysis.symbols.iter().find(|s| {
            s.kind == SymbolKind::Fn
                && s.name == name
                && match prefix {
                    Some(p) => s.module == p || s.module.ends_with(&format!("::{p}")),
                    None => s.module == module,
                }
        });
        if let Some(f) = function.filter(|_| !callee.starts_with('@')) {
            let mut params: Vec<&Symbol> = snap
                .analysis
                .symbols
                .iter()
                .filter(|s| {
                    s.kind == SymbolKind::Param
                        && s.module == f.module
                        && s.container.as_deref() == Some(f.name.as_str())
                })
                .collect();
            params.sort_by_key(|s| (s.span.line, s.span.col));
            return Some(Signature {
                label: f.detail.clone(),
                params: params.iter().map(|p| p.detail.clone()).collect(),
                doc: None,
            });
        }
        let c = self
            .registry
            .commands()
            .into_iter()
            .find(|c| c.name == plain || c.aliases.iter().any(|a| a == plain))?;
        let params = c
            .args
            .iter()
            .enumerate()
            .map(|(i, ty)| {
                let n = c
                    .params
                    .get(i)
                    .and_then(|n| n.clone())
                    .unwrap_or_else(|| format!("arg{}", i + 1));
                format!("{n}: {}", ty.name())
            })
            .collect();
        Some(Signature {
            label: command_signature(&c),
            params,
            doc: c.doc.clone(),
        })
    }

    /// The signature of the call that the position is inside, and the argument the position is at.
    pub fn signature_help(&mut self, source: &str, at: Pos) -> Option<SignatureHelp> {
        let (module, line, col) = self.locate(source, at)?;
        let file = self.snapshot.as_ref()?.file_of(source)?;
        let mut lines: Vec<Vec<char>> =
            (1..=line).map(|l| file.line(l).chars().collect()).collect();
        lines.last_mut()?.truncate(col as usize - 1);
        let known = |callee: &str| self.signature_of(&module, callee).is_some();
        let (calls, open) = scan_calls(&lines, &known);
        let call = &calls[*open.last()?];
        let sig = self.signature_of(&module, &call.callee)?;
        // `f(a, ` has an empty argument being written after the comma, so the last one is the active one.
        let active = call.args.len().saturating_sub(1);
        Some(SignatureHelp {
            label: sig.label.clone(),
            documentation: sig.doc.clone(),
            params: sig.params.clone(),
            active,
        })
    }

    /// Hints in the lines `lines` (1-based) of the text of a script (in a dialect file, of the core source).
    pub(super) fn core_inlay_hints(
        &mut self,
        source: &str,
        lines: core::ops::RangeInclusive<u32>,
    ) -> Vec<InlayHint> {
        let (from, to) = (
            lines.start().saturating_sub(1),
            lines.end().saturating_sub(1),
        );
        self.snapshot();
        let Some(snap) = self.snapshot.as_ref() else {
            return Vec::new();
        };
        let Some(file) = snap.file_of(source) else {
            return Vec::new();
        };
        let module = file.module.clone();
        let mut hints = Vec::new();
        let count = file.text.split('\n').count();
        let lines: Vec<Vec<char>> = (1..=count as u32)
            .map(|l| file.line(l).chars().collect())
            .collect();
        let known = |callee: &str| self.signature_of(&module, callee).is_some();
        let (calls, _) = scan_calls(&lines, &known);
        let wanted = from as usize..=to as usize;
        for call in &calls {
            let Some(sig) = self.signature_of(&module, &call.callee) else {
                continue;
            };
            for (i, &((sl, sc), (el, ec))) in call.args.iter().enumerate() {
                let Some(name) = sig.param_name(i) else {
                    break;
                };
                if !wanted.contains(&sl) || (sl, sc) == (el, ec) {
                    continue;
                }
                let arg: String = if sl == el {
                    lines[sl][sc..ec].iter().collect()
                } else {
                    String::new()
                };
                if arg == name {
                    continue;
                }
                hints.push(InlayHint {
                    pos: Pos::new(sl as u32 + 1, sc as u32 + 1),
                    label: format!("{name}:"),
                    kind: InlayHintKind::Parameter,
                });
            }
        }
        for s in snap.analysis.symbols.iter().filter(|s| {
            s.kind == SymbolKind::Local
                && s.module == module
                && (from + 1..=to + 1).contains(&s.span.line)
        }) {
            let Some((_, ty)) = s.detail.split_once(": ") else {
                continue;
            };
            let text = file.line(s.span.line);
            let chars: Vec<char> = text.chars().collect();
            let start = s.span.col as usize - 1;
            let end = start + s.span.len as usize;
            let before: String = chars[..start.min(chars.len())].iter().collect();
            let after_name = chars.get(end..).unwrap_or(&[]);
            let declared = after_name.iter().find(|c| !c.is_whitespace()) == Some(&':');
            let head = before.trim_end();
            // `let a`, `let mut a`, `for a`, and the second name of `for i, a`.
            let binds = head.ends_with("let")
                || head.ends_with("let mut")
                || head.ends_with("for")
                || (head.ends_with(',') && head.trim_start().starts_with("for "));
            if declared || !binds {
                continue;
            }
            hints.push(InlayHint {
                pos: Pos::new(s.span.line, end as u32 + 1),
                label: format!(": {ty}"),
                kind: InlayHintKind::Type,
            });
        }
        for f in snap
            .fixed_literals
            .iter()
            .filter(|f| !f.exact && f.module == module && (from + 1..=to + 1).contains(&f.line))
        {
            let text = file.line(f.line);
            let chars: Vec<char> = text.chars().collect();
            let mut end = f.col as usize - 1;
            if chars.get(end) == Some(&'-') {
                end += 1;
                while chars.get(end).is_some_and(|c| c.is_whitespace()) {
                    end += 1;
                }
            }
            while chars
                .get(end)
                .is_some_and(|c| c.is_ascii_digit() || *c == '_' || *c == '.')
            {
                end += 1;
            }
            hints.push(InlayHint {
                pos: Pos::new(f.line, end as u32 + 1),
                label: format!("≈ {}", f.value),
                kind: InlayHintKind::Rounded,
            });
        }
        hints
    }
}
