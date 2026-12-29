//! Text replacement in the VM (localization; `spec/host/05-texts.md`).
//!
//! When the VM reaches a stop point, it holds the original arguments and the evaluated values of `${expr}` (`cur_src`).
//! The text table (`texts`) is used only for stop notifications (`Yield`) and for re-rendering the history
//! ([`Vm::render`]). It has nothing to do with position, variables, saves, history, passed stop points or the random
//! generator (the language is not included in saves).

use crate::prelude::*;

use crate::host::texts::{StopCtx, TextIssue, TextTable, localize_args};
use crate::program::StopKind;
use crate::value::Value;
use crate::vm::{StopRecord, StopSrc, Vm, VmError, VmErrorKind, Yield};

impl<'a> Vm<'a> {
    /// Sets the text table that replaces bodies. `None` goes back to the originals.
    ///
    /// Can be called at any time. Replacement changes from the next stop point (the [`Yield`] of the current stop point does
    /// not change; to rebuild it, use [`Vm::refresh_current`]). If the `n` of `${n}` in a translation exceeds the number of
    /// `${expr}` in the original, it is an error (all number errors; the table is not set). Translations with keys not in the
    /// scripts are not errors here ([`TextTable::check`] warns about them).
    pub fn set_texts(&mut self, texts: Option<TextTable>) -> Result<(), Vec<TextIssue>> {
        if let Some(t) = &texts {
            let errors = t.number_errors(&self.program);
            if !errors.is_empty() {
                return Err(errors);
            }
        }
        self.texts = texts;
        Ok(())
    }

    /// The text table currently set.
    pub fn texts(&self) -> Option<&TextTable> {
        self.texts.as_ref()
    }

    /// Returns the stop notification of the current stop point with its bodies (plain lines, quote lines, option texts)
    /// rebuilt with the current text table.
    ///
    /// Can only be called while stopped (otherwise `NotStopped`). Uses the originals and the evaluated `${expr}` values held by
    /// the VM, without re-evaluating expressions (the same values even if variables changed). Position, variables, passed stop
    /// points, history and the random generator do not change, and nothing is added to the history. For stop points without
    /// bodies, returns the same notification. The returned notification becomes [`Vm::current`] from then on.
    pub fn refresh_current(&mut self) -> Result<Yield, VmError> {
        let crate::vm::State::Stopped { ordinal } = self.state else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        let (
            Some(Yield::Stop {
                command,
                id,
                type_arg,
                ..
            }),
            Some(src),
        ) = (&self.current, &self.cur_src)
        else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        let (command, id, type_arg, src) = (*command, id.clone(), type_arg.clone(), src.clone());
        let (y, ..) = self.localized_stop(ordinal, command, id, type_arg, &src);
        self.current = Some(y.clone());
        Ok(y)
    }

    /// Rebuilds the arguments of one history entry with the current text table (bodies become translations; those not in the
    /// table stay as the original). The history holds the originals and evaluated values, so it also works with history
    /// after a load.
    pub fn render(&self, record: &StopRecord) -> Vec<Value> {
        // The stop point is looked up in the scripts by the label and the hash (the history only has those and the ordinal)
        let at = self.find_recorded(record);
        let text_arg = at.and_then(|(l, s)| self.program.labels[l].stops[s].text_arg);
        let ctx = StopCtx {
            program: &self.program,
            kind: record.kind,
            label: &record.label,
            key: record.key.as_deref(),
            text_arg,
            at,
        };
        localize_args(self.texts.as_ref(), &ctx, &record.args, &record.values)
    }

    /// Finds the stop point of a history entry in the scripts: the one in its label with the same hash, nearest to where it
    /// was.
    fn find_recorded(&self, record: &StopRecord) -> Option<(usize, usize)> {
        let (module, name) = crate::base::ident::split_last(&record.label)?;
        let l = crate::vm::save::find_label(&self.program, module, name)?;
        let s = self.program.labels[l]
            .stops
            .iter()
            .enumerate()
            .filter(|(_, st)| st.hash == record.hash)
            .min_by_key(|(i, _)| (*i as i64 - i64::from(record.ordinal)).unsigned_abs())?
            .0;
        Some((l, s))
    }

    /// Returns the body of one history entry (a plain line or quote line) as a string rebuilt with the current text table.
    /// `None` for stop points without exactly one body (`@` commands, choices; for a choice, [`Vm::render`] gives the `list`
    /// of option texts).
    pub fn history_text(&self, record: &StopRecord) -> Option<String> {
        let at = match record.kind {
            StopKind::Plain => 0,
            StopKind::Quote => 1,
            _ => return None,
        };
        match self.render(record).into_iter().nth(at)? {
            Value::Str(s) => Some(s.to_string()),
            _ => None,
        }
    }

    /// Rebuilds the original arguments with the current text table (the `ordinal`-th stop point of the current label).
    /// `label` and `key` are `module::label` and `module::label#id` of the stop point.
    pub(in crate::vm) fn localize(
        &self,
        ordinal: u32,
        label: &str,
        key: Option<&str>,
        args: &[Value],
        values: &[Vec<String>],
    ) -> Vec<Value> {
        let stop = &self.program.labels[self.label].stops[ordinal as usize];
        let ctx = StopCtx {
            program: &self.program,
            kind: stop.kind,
            label,
            key,
            text_arg: stop.text_arg,
            at: Some((self.label, ordinal as usize)),
        };
        localize_args(self.texts.as_ref(), &ctx, args, values)
    }

    /// The stop notification of the `ordinal`-th stop point of the current label, with the arguments rebuilt from `src` with
    /// the current text table. Also returns `module::label` and `module::label#id` of the stop point.
    pub(in crate::vm) fn localized_stop(
        &mut self,
        ordinal: u32,
        command: crate::CommandId,
        id: Option<String>,
        type_arg: Option<Box<crate::TypeArg>>,
        src: &StopSrc,
    ) -> (Yield, Shared<str>, Option<Shared<str>>) {
        let label = self.names.label(&self.program, self.label);
        let key = id
            .as_deref()
            .map(|id| self.names.key(&self.program, self.label, ordinal, id));
        let y = Yield::Stop {
            command,
            args: self.localize(ordinal, &label, key.as_deref(), &src.args, &src.values),
            id,
            type_arg,
            fiber: self.fibers.cur,
        };
        (y, label, key)
    }

    /// Reached a stop point. Remembers the original notification `orig` and the current `${expr}` values, records it in the
    /// history, and returns the replaced notification after making it `current`.
    pub(in crate::vm) fn arrive(&mut self, orig: Yield, ordinal: u32) -> Yield {
        let Yield::Stop {
            command,
            args,
            id,
            type_arg,
            ..
        } = &orig
        else {
            return orig;
        };
        let src = Arc::new(StopSrc {
            args: args.as_slice().into(),
            values: core::mem::take(&mut self.cap).into(),
        });
        let command = *command;
        let (y, label, key) =
            self.localized_stop(ordinal, command, id.clone(), type_arg.clone(), &src);
        self.cur_src = Some(src.clone());
        self.mark_stop_order();
        self.record_current(command, ordinal, label, key, &src);
        self.current = Some(y.clone());
        y
    }

    /// Makes the original notification rebuilt by a load or by reading persistent data the current stop point (not recorded
    /// in the history). `cap` are the `${expr}` values when it was rebuilt.
    pub(in crate::vm) fn install_current(&mut self, orig: Yield, ordinal: u32) {
        let Yield::Stop {
            command,
            args,
            id,
            type_arg,
            ..
        } = &orig
        else {
            self.current = Some(orig);
            return;
        };
        let src = StopSrc {
            args: args.as_slice().into(),
            values: self.cap.as_slice().into(),
        };
        let (y, ..) = self.localized_stop(ordinal, *command, id.clone(), type_arg.clone(), &src);
        self.cur_src = Some(Arc::new(src));
        self.current = Some(y);
    }
}
