//! Making the body of a save from the state of the VM.

use super::*;
use crate::base::ops::SiteLocals;

/// Where a flow is, for saving it.
pub(super) struct FlowView<'v> {
    label: usize,
    pc: usize,
    locals: &'v [Value],
    in_block: bool,
    frames: &'v [Frame],
    /// Stopped at this stop point; `None` when waiting in `join` (just after the `Join` instruction).
    ordinal: Option<u32>,
}

impl<'a> Vm<'a> {
    pub(super) fn save_body(&self, with_history: bool) -> Result<SaveBody, VmError> {
        let idle = self.is_idle();
        let ordinal = match self.state {
            State::Stopped { ordinal } => ordinal,
            _ if idle => return self.idle_body(with_history),
            _ => return Err(self.misuse(VmErrorKind::NotStopped)),
        };
        let program = &self.program;
        let code = &program.labels[self.label];
        let FlowParts {
            position,
            locals,
            frames,
            blocks,
        } = self.flow_parts(&FlowView {
            label: self.label,
            pc: self.pc,
            locals: &self.locals,
            in_block: self.in_block,
            frames: &self.frames,
            ordinal: Some(ordinal),
        });
        let mut body = SaveBody {
            schema_version: program.schema_version(),
            package_versions: program.package_schema_versions(),
            types: Vec::new(),
            var_types: Vec::new(),
            decls: Vec::new(),
            local_tys: LocalTys::new(),
            position,
            vars: NamedValues::default(),
            host_vars: Vec::new(),
            slices: match self.save_slices(false) {
                Ok(s) => s,
                Err(name) => return Err(self.misuse(VmErrorKind::SliceSerialize(name))),
            },
            locals,
            frames,
            visited: Vec::new(),
            once_done: Vec::new(),
            rng: self.args_rng.main.state(),
            history: if with_history {
                self.history()
                    .iter()
                    .map(|r| SavedRecord::from_record(r))
                    .collect()
            } else {
                Vec::new()
            },
            prints: if with_history {
                vec![LabelPrint {
                    module: program.modules[code.module as usize].clone(),
                    label: code.name.clone(),
                    stops: label_stops(code),
                }]
            } else {
                Vec::new()
            },
            rules: Vec::new(),
            blocks,
            idle: false,
            host_entry: self.host_entry,
            rng_seed: self.args_rng.seed(),
            rng_streams: self.args_rng.stream_states(),
            replay: if with_history {
                self.replay_body(ordinal)?
            } else {
                None
            },
            fibers: self.fibers_body(with_history)?,
            shown: if with_history {
                shown(
                    program,
                    self.cur_src.as_deref(),
                    &self.choice,
                    ordinal,
                    code,
                )
            } else {
                None
            },
        };
        self.fill_common(&mut body);
        Ok(body)
    }

    /// The position, local variables and call stack of a flow.
    fn flow_parts(&self, v: &FlowView<'_>) -> FlowParts {
        let program = &self.program;
        let code = &program.labels[v.label];
        // The locals of a block's entries are kept by the topmost entry of the group; they are saved with the owner
        let n = v.frames.len();
        let in_block = |i: usize| {
            if i == n {
                v.in_block
            } else {
                v.frames[i].in_block
            }
        };
        let owner_of: Vec<usize> = (0..=n).map(|i| block_owner(in_block, i)).collect();
        let held = |owner: usize| -> &[Value] {
            let top = (0..=n)
                .rev()
                .find(|&i| owner_of[i] == owner)
                .unwrap_or(owner);
            if top == n {
                v.locals
            } else {
                &v.frames[top].locals
            }
        };
        // Where each entry waits in its label
        let site = |i: usize| {
            let (lc, ret_pc) = match (v.frames.get(i), v.ordinal) {
                (Some(f), _) => (&program.labels[f.label], f.ret_pc),
                (None, Some(ordinal)) => return Some(&code.stops[ordinal as usize].locals),
                (None, None) => (code, v.pc),
            };
            call_site(lc, ret_pc).map(|s| &lc.calls[s].locals)
        };
        let site_of = |owner: usize| -> Option<SiteLocals> {
            let mut all = site(owner)?.clone();
            for i in (owner + 1..=n).filter(|&i| owner_of[i] == owner) {
                all.union(site(i)?);
            }
            Some(all)
        };
        let blocks: Vec<BlockEntry> = (0..=n)
            .filter(|&i| owner_of[i] != i)
            .map(|i| BlockEntry {
                entry: i as u32,
                owner: owner_of[i] as u32,
            })
            .collect();
        let frames = v
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let lc = &program.labels[f.label];
                FrameBody {
                    position: call_position(program, lc, f.ret_pc),
                    calls: lc.calls.iter().map(|c| c.hash).collect(),
                    locals: if owner_of[i] == i {
                        save_locals(program, lc, held(i), site_of(i).as_ref())
                    } else {
                        Vec::new()
                    },
                    from: f.from,
                }
            })
            .collect();
        let position = match v.ordinal {
            Some(ordinal) => {
                let stop = &code.stops[ordinal as usize];
                Position {
                    module: program.modules[code.module as usize].clone(),
                    label: code.name.clone(),
                    id: stop.id.clone(),
                    hash: stop.hash,
                    ordinal,
                }
            }
            None => call_position(program, code, v.pc),
        };
        FlowParts {
            position,
            locals: if v.in_block {
                Vec::new()
            } else {
                save_locals(program, code, held(n), site(n))
            },
            frames,
            blocks,
        }
    }

    /// The fibers of a save (the flows other than the one stopped at the save's position).
    fn fibers_body(&self, with_prints: bool) -> Result<FibersBody, VmError> {
        let program = &self.program;
        let f = &self.fibers;
        let held = if f.ends.is_empty() && f.channels.is_empty() {
            Default::default()
        } else {
            let mut held = self.held_in_variables();
            // The arguments shown can be the only ones to hold a handle
            let parked = f.parked.iter().map(|p| &p.cur_src);
            for src in parked.chain([&self.cur_src]).flatten() {
                for v in src.args.iter() {
                    crate::vm::fiber::collect_handles(v, &mut held);
                }
            }
            held
        };
        let root = |r: &Option<crate::vm::fiber::Root>| {
            r.as_ref().map(|r| {
                let lc = &program.labels[r.label];
                RootBody {
                    module: program.modules[lc.module as usize].clone(),
                    label: lc.name.clone(),
                    args: r.args.iter().map(|v| saved_named(program, v)).collect(),
                }
            })
        };
        let mut flows = Vec::with_capacity(f.parked.len());
        for p in &f.parked {
            let (ordinal, joining, receiving, sending, selecting) = match &p.wait {
                crate::vm::fiber::Wait::Stopped { ordinal } => {
                    (Some(*ordinal), None, None, None, Vec::new())
                }
                crate::vm::fiber::Wait::Joining(t) => (None, Some(t.get()), None, None, Vec::new()),
                crate::vm::fiber::Wait::Receiving(c) => {
                    (None, None, Some(c.get()), None, Vec::new())
                }
                crate::vm::fiber::Wait::Sending { channel, value } => (
                    None,
                    None,
                    None,
                    Some((channel.get(), saved_named(program, value))),
                    Vec::new(),
                ),
                crate::vm::fiber::Wait::Selecting(items) => (
                    None,
                    None,
                    None,
                    None,
                    items
                        .iter()
                        .map(|w| match w {
                            crate::vm::fiber::SelectWait::Join(t) => SavedSelectWait::Join(t.get()),
                            crate::vm::fiber::SelectWait::JoinNext(ts) => {
                                SavedSelectWait::JoinNext(ts.iter().map(|t| t.get()).collect())
                            }
                            crate::vm::fiber::SelectWait::Command(t) => {
                                SavedSelectWait::Command(t.get())
                            }
                            crate::vm::fiber::SelectWait::Recv(c) => SavedSelectWait::Recv(c.get()),
                            crate::vm::fiber::SelectWait::Send { channel, value } => {
                                SavedSelectWait::Send(channel.get(), saved_named(program, value))
                            }
                            crate::vm::fiber::SelectWait::Disabled => SavedSelectWait::Disabled,
                        })
                        .collect(),
                ),
                // Every flow that can run has run before the VM stops
                crate::vm::fiber::Wait::Ready => {
                    return Err(self.misuse(VmErrorKind::NotStopped));
                }
            };
            let parts = self.flow_parts(&FlowView {
                label: p.label,
                pc: p.pc,
                locals: &p.locals,
                in_block: p.in_block,
                frames: &p.frames,
                ordinal,
            });
            let lc = &program.labels[p.label];
            flows.push(FlowBody {
                id: p.id.get(),
                root: root(&p.root),
                joining,
                receiving,
                sending,
                selecting,
                scopes: p
                    .scopes
                    .iter()
                    .map(|s| s.iter().map(|id| id.get()).collect())
                    .collect(),
                position: parts.position,
                locals: parts.locals,
                frames: parts.frames,
                blocks: parts.blocks,
                prints: if with_prints && ordinal.is_some() {
                    vec![LabelPrint {
                        module: program.modules[lc.module as usize].clone(),
                        label: lc.name.clone(),
                        stops: label_stops(lc),
                    }]
                } else {
                    Vec::new()
                },
                calls: lc.calls.iter().map(|c| c.hash).collect(),
                rng: p.args_rng.main.state(),
                rng_streams: p.args_rng.stream_states(),
                seq: p.seq,
                origin: origin(p.origin),
                from: p.from,
                shown: ordinal.filter(|_| with_prints).and_then(|ordinal| {
                    shown(program, p.cur_src.as_deref(), &p.choice, ordinal, lc)
                }),
            });
        }
        Ok(FibersBody {
            cur: f.cur.get(),
            cur_root: root(&f.cur_root),
            cur_seq: f.cur_seq,
            ends: f
                .ends
                .iter()
                .filter(|(id, _)| held.fibers.contains(id))
                .map(|(id, e)| {
                    let end = match e {
                        End::Returned(v) => SavedEnd::Returned(saved_named(program, v)),
                        End::Cancelled => SavedEnd::Cancelled,
                        End::Failed(code) => SavedEnd::Failed(code.clone()),
                    };
                    EndedFiber {
                        fiber: id.get(),
                        end,
                    }
                })
                .collect(),
            last: f.last,
            seq: f.seq,
            rng_now: (!flows.is_empty()
                || f.cur != crate::FiberId::MAIN
                || self.rng != self.args_rng)
                .then(|| (self.rng.main.state(), self.rng.stream_states())),
            waited: f
                .waited
                .iter()
                .filter(|(id, seq, _)| self.stop_seq_of(*id) == Some(*seq))
                .map(|(id, seq, d)| Waited {
                    fiber: id.get(),
                    seq: *seq,
                    time: *d,
                })
                .collect(),
            flows,
            channels: f
                .channels
                .iter()
                .filter(|(id, _)| held.channels.contains(id))
                .map(|(id, ch)| ChannelBody {
                    id: id.get(),
                    queue: ch.queue.iter().map(|v| saved_named(program, v)).collect(),
                    closed: ch.closed,
                    capacity: ch.capacity,
                    broadcast: ch.broadcast,
                    subscribers: ch.subscribers.iter().map(|s| s.get()).collect(),
                    elem_ty: ch.elem_ty.as_ref().map_or(0, |t| type_id(program, t)),
                    elem: ch.elem_ty.clone(),
                    lagged: ch.lagged,
                })
                .collect(),
            last_channel: f.last_channel,
            cur_scopes: f
                .cur_scopes
                .iter()
                .map(|s| s.iter().map(|id| id.get()).collect())
                .collect(),
            cur_origin: origin(f.cur_origin),
            cur_from: f.cur_from,
        })
    }

    /// Fills in the parts of a save body that do not depend on the position: variables and their types, labels entered,
    /// `once` already chosen, and the rule versions of packages.
    fn fill_common(&self, body: &mut SaveBody) {
        let program = &self.program;
        let vars: Vec<(String, SavedValue)> = program
            .globals
            .iter()
            .zip(&self.globals)
            .filter(|(g, _)| !g.persistent)
            .map(|(g, v)| {
                (
                    global_name(program, g.module, &g.name),
                    saved_named(program, v),
                )
            })
            .collect();
        let host_vars: Vec<(String, SavedValue)> = self
            .registry
            .vars()
            .iter()
            .zip(&self.host_vars)
            .filter(|(d, _)| d.kind == Kind::Save)
            .map(|(d, v)| (d.name.clone(), SavedValue::from_value(v)))
            .collect();
        let var_types = program
            .globals
            .iter()
            .filter(|g| !g.persistent)
            .map(|g| (global_name(program, g.module, &g.name), g.ty.name()))
            .chain(
                self.registry
                    .vars()
                    .iter()
                    .filter(|d| d.kind == Kind::Save)
                    .map(|d| (d.name.clone(), d.ty.name())),
            )
            .collect();
        body.vars = NamedValues(vars);
        body.host_vars = host_vars;
        body.var_types = var_types;
        body.visited = self
            .visited
            .iter()
            .map(|&l| {
                let lc = &program.labels[l as usize];
                (program.modules[lc.module as usize].clone(), lc.name.clone())
            })
            .collect();
        body.once_done = self
            .once_done
            .iter()
            .map(|(l, id)| {
                let lc = &program.labels[l as usize];
                (
                    program.modules[lc.module as usize].clone(),
                    lc.name.clone(),
                    id.to_string(),
                )
            })
            .collect();
        body.rules = self
            .registry
            .package_entries()
            .iter()
            .map(|e| (e.name.clone(), e.rules_version))
            .collect();
    }

    /// The body of a save taken while idle: the variables, package state, labels entered and random generator, without a
    /// position.
    pub(super) fn idle_body(&self, with_history: bool) -> Result<SaveBody, VmError> {
        let program = &self.program;
        let mut body = SaveBody {
            schema_version: program.schema_version(),
            package_versions: program.package_schema_versions(),
            types: Vec::new(),
            var_types: Vec::new(),
            decls: Vec::new(),
            local_tys: LocalTys::new(),
            position: Position {
                module: String::new(),
                label: String::new(),
                id: None,
                hash: 0,
                ordinal: 0,
            },
            vars: NamedValues::default(),
            host_vars: Vec::new(),
            slices: match self.save_slices(false) {
                Ok(s) => s,
                Err(name) => return Err(self.misuse(VmErrorKind::SliceSerialize(name))),
            },
            locals: Vec::new(),
            frames: Vec::new(),
            visited: Vec::new(),
            once_done: Vec::new(),
            rng: self.rng.main.state(),
            history: if with_history {
                self.history()
                    .iter()
                    .map(|r| SavedRecord::from_record(r))
                    .collect()
            } else {
                Vec::new()
            },
            prints: Vec::new(),
            rules: Vec::new(),
            blocks: Vec::new(),
            idle: true,
            host_entry: false,
            rng_seed: self.rng.seed(),
            rng_streams: self.rng.stream_states(),
            replay: None,
            // The numbering goes on: a replay from here numbers the stops and the fibers as the run did
            fibers: FibersBody {
                last: self.fibers.last,
                seq: self.fibers.seq,
                last_channel: self.fibers.last_channel,
                ..FibersBody::default()
            },
            shown: None,
        };
        self.fill_common(&mut body);
        Ok(body)
    }
}

/// What the stop point `ordinal` of `code` shows.
fn shown(
    program: &Program,
    src: Option<&crate::vm::StopSrc>,
    choice: &crate::vm::ChoiceBuild,
    ordinal: u32,
    code: &LabelCode,
) -> Option<Shown> {
    let src = src?;
    Some(Shown {
        args: src.args.iter().map(|v| saved_named(program, v)).collect(),
        values: src.values.to_vec(),
        options: match code.stops[ordinal as usize].choice {
            Some(_) => choice.orig.clone(),
            None => Vec::new(),
        },
        compute_first: false,
    })
}
