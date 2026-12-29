//! Text with interpolations and stop points.

use super::*;

impl RegGen<'_> {
    /// Joins string parts into one string. If `record`, adds the values of `${expr}` to the current record of the body.
    pub(super) fn text(
        &mut self,
        parts: &[TextPiece],
        record: bool,
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        if let [only] = parts {
            let v = match only {
                TextPiece::Lit(t) => {
                    let d = self.dst(want);
                    let k = self.konst(Value::Str(t.clone().into()));
                    self.emit(RegOp::Const { dst: r(d), k }, line);
                    return d;
                }
                TextPiece::Interp { expr, to_str } => {
                    let v = self.expr(*expr, None);
                    if *to_str {
                        let d = self.dst(want);
                        self.emit(RegOp::ToStr { dst: r(d), a: r(v) }, line);
                        d
                    } else {
                        v
                    }
                }
            };
            if record {
                self.emit(RegOp::Capture { src: r(v) }, line);
            }
            return match want {
                Some(d) if d != v => {
                    self.emit(
                        RegOp::Move {
                            dst: r(d),
                            src: r(v),
                        },
                        line,
                    );
                    d
                }
                _ => v,
            };
        }
        let d = self.dst(want);
        let start = self.temps(parts.len());
        for (i, p) in parts.iter().enumerate() {
            let slot = start + i as u32;
            match p {
                TextPiece::Lit(t) => {
                    let k = self.konst(Value::Str(t.clone().into()));
                    self.emit(RegOp::Const { dst: r(slot), k }, line);
                }
                TextPiece::Interp { expr, to_str } => {
                    self.expr(*expr, Some(slot));
                    if *to_str {
                        self.emit(
                            RegOp::ToStr {
                                dst: r(slot),
                                a: r(slot),
                            },
                            line,
                        );
                    }
                    if record {
                        self.emit(RegOp::Capture { src: r(slot) }, line);
                    }
                }
            }
        }
        self.emit(
            RegOp::Concat {
                dst: r(d),
                start: r(start),
                n: parts.len() as u16,
            },
            line,
        );
        d
    }

    /// A stop point. Starts the sequence of instructions that compute the arguments with `ArgsBegin`, then adds the stopping
    /// instruction and the stop point information.
    pub(super) fn stop(&mut self, stop: &Stop, want: Option<u32>, line: u32) -> u32 {
        for s in &stop.pre {
            self.stmt(*s);
        }
        let d = self.dst(want);
        let start = self.temps(stop.args.len());
        let args_pc = self.here();
        self.emit(RegOp::ArgsBegin, line);
        let entered = self.out.stops.len() as u32;
        if let Some(id) = &stop.mark_seen {
            let key = self.out.code.names.intern(id.clone());
            self.emit(RegOp::MarkSeen { key, stop: entered }, line);
        } else {
            self.emit(RegOp::MarkRead { stop: entered }, line);
        }
        for (i, a) in stop.args.iter().enumerate() {
            if a.text {
                self.emit(RegOp::TextBegin, self.ir.exprs[a.expr].line);
            }
            self.expr(a.expr, Some(start + i as u32));
        }
        let ordinal = self.out.stops.len() as u32;
        let pc = self.here();
        self.emit(
            RegOp::Stop {
                dst: r(d),
                start: r(start),
                n: stop.args.len() as u16,
                cmd: stop.cmd,
                stop: ordinal,
            },
            line,
        );
        self.push_stop(&stop.info, args_pc, pc);
        d
    }
}
