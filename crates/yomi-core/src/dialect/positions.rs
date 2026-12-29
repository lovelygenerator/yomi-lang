//! Putting the positions of a compiled program back into the dialect files its modules were lowered from.

use super::*;
use crate::base::hash::HashMap;
use crate::base::ops::{BodyMap, PartMap};
use crate::base::source_pos::{SourcePos, SourceRange, TextSpan};
use crate::program::{RegCode, RegOp};
use crate::tooling::source_map::{BodyPart, CallArg};

/// A lowered file with its lines split and its spans sorted once, for the many positions of a program.
struct Mapper<'a> {
    lowered: &'a Lowered,
    core: Rows<'a>,
    src: Rows<'a>,
    /// In the order of the core lines (stable: the order of the file inside a line).
    spans: Vec<SpanMap>,
}

impl<'a> Mapper<'a> {
    fn new(lowered: &'a Lowered, src: &'a str) -> Self {
        let mut spans = lowered.spans.clone();
        spans.sort_by_key(|s| s.core_line);
        Mapper {
            lowered,
            core: Rows::new(&lowered.core),
            src: Rows::new(src),
            spans,
        }
    }

    /// The line of an instruction (0: it has none).
    fn line(&self, line: &mut u32) {
        if *line != 0 {
            *line = self.lowered.dialect_line(*line);
        }
    }

    fn both(&self, start: SourcePos, end: SourcePos) -> (SourcePos, SourcePos) {
        let from = self.spans.partition_point(|s| s.core_line < start.line);
        let to = self.spans.partition_point(|s| s.core_line <= start.line);
        let (a, b, _) = self.lowered.put_back(
            self.core.get(start.line),
            |line| self.src.get(line),
            &self.spans[from..to],
            (start.line, start.col),
            (end.line, end.col),
        );
        (SourcePos::new(a.0, a.1), SourcePos::new(b.0, b.1))
    }

    fn pos(&self, pos: &mut SourcePos) {
        *pos = self.both(*pos, *pos).0;
    }

    fn line_col(&self, line: &mut u32, col: &mut u32) {
        let mut pos = SourcePos::new(*line, *col);
        self.pos(&mut pos);
        (*line, *col) = (pos.line, pos.col);
    }

    fn range(&self, range: &mut SourceRange) {
        if range.start.line == range.end.line {
            (range.start, range.end) = self.both(range.start, range.end);
        } else {
            self.pos(&mut range.start);
            self.pos(&mut range.end);
            // The lines of a lowering can be in another order than those of the dialect file
            range.end = range.end.max(range.start);
        }
    }

    fn spans(&self, spans: &mut [TextSpan]) {
        for s in spans {
            self.pos(&mut s.at);
        }
    }

    fn parts(&self, parts: &mut [BodyPart]) {
        for p in parts {
            match p {
                BodyPart::Text { spans, .. } => self.spans(spans),
                BodyPart::Interp { range, .. } => self.range(range),
            }
        }
    }

    fn body(&self, map: &mut Option<Arc<BodyMap>>) {
        if let Some(map) = map {
            self.body_map(map);
        }
    }

    fn body_map(&self, map: &mut Arc<BodyMap>) {
        let map = Arc::make_mut(map);
        self.range(&mut map.range);
        for p in &mut map.parts {
            match p {
                PartMap::Text(spans) => self.spans(spans),
                PartMap::Interp(range) => self.range(range),
            }
        }
    }
}

/// Puts the positions of `program` back into the dialect files (`spec/host/20-dialects.md` 20.4): `lowered` gives, for a
/// module, how it was lowered and its text before that.
pub(super) fn put_back<'a>(
    program: &mut Program,
    lowered: impl Fn(&str) -> Option<(&'a Lowered, &'a str)>,
) {
    let mappers: HashMap<String, Mapper<'a>> = program
        .modules
        .iter()
        .filter_map(|m| lowered(m).map(|(l, src)| (m.clone(), Mapper::new(l, src))))
        .collect();
    if mappers.is_empty() {
        return;
    }
    let of = |i: u32| mappers.get(&program.modules[i as usize]);
    // The bodies of expanded `fn`s are in the code of their callers, with the lines of their own modules
    let fn_modules: Vec<u32> = program.fns.iter().map(|f| f.module).collect();
    let code = |module: u32, reg: &mut RegCode, lines: &mut [u32]| {
        let own = reg.own_len();
        let at = |inlines: &[crate::program::InlineSite], pc: usize| {
            if pc < own {
                return of(module);
            }
            let i = inlines.partition_point(|s| s.start as usize <= pc);
            of(fn_modules[inlines[i - 1].f as usize])
        };
        for (pc, line) in lines.iter_mut().enumerate() {
            if let Some(m) = at(&reg.inlines, pc) {
                m.line(line);
            }
        }
        for (pc, op) in reg.ops.iter_mut().enumerate() {
            if let RegOp::ContractFail { info, .. } = op
                && let Some(m) = at(&reg.inlines, pc)
            {
                m.line_col(&mut info.line, &mut info.col);
            }
        }
    };
    let touched = |module: u32, reg: &RegCode| {
        of(module).is_some()
            || reg
                .inlines
                .iter()
                .any(|s| of(fn_modules[s.f as usize]).is_some())
    };
    for f in &mut program.fns {
        if touched(f.module, &f.reg) {
            let f = Arc::make_mut(f);
            code(f.module, &mut f.reg, &mut f.lines);
        }
    }
    for l in &mut program.labels {
        if !touched(l.module, &l.reg) {
            continue;
        }
        let l = Arc::make_mut(l);
        code(l.module, &mut l.reg, &mut l.lines);
        let Some(m) = of(l.module) else { continue };
        for c in &mut l.calls {
            m.line(&mut c.line);
        }
        for s in &mut l.stops {
            m.line_col(&mut s.line, &mut s.col);
            m.body(&mut s.map);
            for o in s.choice.iter_mut().flat_map(|c| &mut c.options) {
                m.line(&mut o.line);
                m.body(&mut o.map);
            }
        }
    }
    for s in &mut program.id_sites {
        if let Some(m) = of(s.module) {
            m.line_col(&mut s.line, &mut s.col);
        }
    }
    for d in &mut program.identities {
        if let Some(m) = of(d.module) {
            m.pos(&mut d.name_at);
            m.body_map(&mut d.map);
        }
    }
    let of = |name: &str| mappers.get(name);
    let args = |module: &str, args: &mut [CallArg]| {
        for a in args {
            if let Some(m) = of(module) {
                m.range(&mut a.range);
            }
            for o in &mut a.origins {
                if let Some(m) = of(&o.module) {
                    m.pos(&mut o.at);
                }
            }
        }
    };
    for c in &mut program.command_calls {
        if let Some(m) = of(&c.module) {
            m.range(&mut c.range);
        }
        args(&c.module, &mut c.args);
    }
    for c in &mut program.unit_calls {
        if let Some(m) = of(&c.module) {
            m.range(&mut c.range);
        }
        args(&c.module, &mut c.args);
    }
    for s in &mut program.strings {
        if let Some(m) = of(&s.module) {
            m.range(&mut s.range);
            m.parts(&mut s.parts);
        }
    }
    for u in &mut program.units {
        if let Some(m) = of(&u.module) {
            m.pos(&mut u.name_at);
        }
    }
    for t in &mut program.label_transitions {
        if let Some(m) = of(&t.module) {
            m.pos(&mut t.at);
        }
    }
}
