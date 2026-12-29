//! The call stack and variables shown by the client, and changing a variable.

use super::*;

impl<'a, O: Write> Server<'a, O> {
    /// The live fibers as threads, named after the label each started with.
    pub(super) fn threads(&mut self) -> Vec<Json> {
        let main = json!({ "id": thread_of(FiberId::MAIN), "name": "main" });
        let Some(l) = self.launched.as_mut() else {
            return vec![main];
        };
        let fibers = l.vm.fibers();
        if fibers.len() <= 1 {
            return vec![main];
        }
        fibers
            .into_iter()
            .map(|f| {
                let name = if f == FiberId::MAIN {
                    "main".to_string()
                } else {
                    let label =
                        l.vm.call_stack_of(f)
                            .ok()
                            .and_then(|s| s.last().map(|frame| frame.name.clone()))
                            .unwrap_or_default();
                    format!("{label} [fiber {f}]")
                };
                json!({ "id": thread_of(f), "name": name })
            })
            .collect()
    }

    /// The call stack of `thread` (the paused flow when `None`). The frames of a flow that is not paused get ids from
    /// `OTHER_FRAMES` on, which show no variables.
    pub(super) fn stack_trace(&mut self, thread: Option<i64>) -> Result<Json, String> {
        let not_stopped = self.stop_message();
        let Some(l) = self.launched.as_mut() else {
            return Err(not_stopped);
        };
        let current = l.vm.current_fiber();
        let fiber = thread
            .and_then(|t| u32::try_from(t - 1).ok())
            .map_or(current, FiberId::new);
        let (frames, first) = if fiber == current {
            (l.vm.call_stack().map_err(|_| not_stopped)?, 0)
        } else {
            (
                l.vm.call_stack_of(fiber).map_err(|_| not_stopped)?,
                OTHER_FRAMES,
            )
        };
        let list: Vec<Json> = frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let path = shown_path(&modules::path_of(&l.files, &f.module));
                let name = Path::new(&path)
                    .file_name()
                    .map_or(path.clone(), |n| n.to_string_lossy().into_owned());
                json!({
                    "id": first + i as i64,
                    "name": f.name,
                    "source": { "name": name, "path": path },
                    "line": f.line,
                    "column": 1,
                })
            })
            .collect();
        Ok(json!({ "stackFrames": list, "totalFrames": list.len() }))
    }

    pub(super) fn variables(&mut self, reference: i64) -> Result<Json, String> {
        let not_stopped = self.stop_message();
        let Some(l) = &self.launched else {
            return Err(not_stopped);
        };
        let frame = ((reference - 1) / 2) as usize;
        let vars = if reference % 2 == 1 {
            l.vm.frame_variables(frame).map_err(|_| not_stopped)?
        } else {
            l.vm.variables().into_iter().filter(|v| !v.local).collect()
        };
        let qualify = l.program.module_names().count() > 1;
        let list: Vec<Json> = vars
            .iter()
            .map(|v| {
                let name = match &v.module {
                    Some(m) if qualify => format!("{m}::{}", v.name),
                    _ => v.name.clone(),
                };
                json!({ "name": name, "value": v.value.to_repl_text(), "variablesReference": 0 })
            })
            .collect();
        Ok(json!({ "variables": list }))
    }

    /// `setVariable`: a local variable of a frame or a module variable, of type int, float, bool or str. The value is read as
    /// the variable shows it (a str in `"`; a str without them is taken as it is).
    pub(super) fn set_variable(
        &mut self,
        reference: i64,
        name: &str,
        text: &str,
    ) -> Result<Json, String> {
        if let Stop::Failed(_) = self.stop {
            return Err(self.msg("debug-failed"));
        }
        let not_stopped = self.stop_message();
        let Some(l) = &mut self.launched else {
            return Err(not_stopped);
        };
        let frame = ((reference - 1) / 2) as usize;
        let local = reference % 2 == 1;
        let (current, module, plain) = if local {
            let vars = l.vm.frame_variables(frame).map_err(|_| not_stopped)?;
            let found = vars.into_iter().find(|v| v.name == name);
            (found.map(|v| v.value), None, name.to_string())
        } else {
            let (module, plain) = match name.rsplit_once("::") {
                Some((m, n)) => (m.to_string(), n.to_string()),
                None => (
                    l.program
                        .module_names()
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                    name.to_string(),
                ),
            };
            let is_module = l.program.module_names().any(|m| m == module);
            let found = l.vm.variables().into_iter().find(|v| {
                !v.local && v.name == plain && v.module.as_deref() == Some(module.as_str())
            });
            if found.is_some() && !is_module {
                return Err(self.msg("dap-set-host"));
            }
            (found.map(|v| v.value), Some(module), plain)
        };
        let Some(current) = current else {
            return Err(self
                .loc
                .fmt("debug-var-unknown", Some(&one_arg("text", name))));
        };
        let value = match evaluate_value(&l.vm, frame, &current, text) {
            Ok(v) => v,
            Err(ValueError::Bad) => {
                return Err(self
                    .loc
                    .fmt("dap-set-bad-value", Some(&one_arg("text", text))));
            }
            Err(ValueError::Runtime(e)) => return Err(vm_error_message(self.loc, &e)),
        };
        let written = match &module {
            None => l.vm.set_frame_variable(frame, &plain, value),
            Some(m) => l.vm.set_module_variable(m, &plain, value),
        };
        written.map_err(|e| vm_error_message(self.loc, &e))?;
        let shown = match module {
            None => l.vm.frame_variables(frame),
            Some(_) => Ok(l.vm.variables()),
        }
        .ok()
        .and_then(|vars| vars.into_iter().find(|v| v.name == plain))
        .map(|v| v.value.to_repl_text())
        .unwrap_or_default();
        Ok(json!({ "value": shown, "variablesReference": 0 }))
    }
}
