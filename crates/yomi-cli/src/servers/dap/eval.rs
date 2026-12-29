//! Evaluating expressions and commands from the Debug Console, and checking breakpoint conditions.

use super::*;

impl<'a, O: Write> Server<'a, O> {
    pub(super) fn evaluate(&mut self, request: &Json, args: &Json) -> io::Result<Flow> {
        let expression = args["expression"].as_str().unwrap_or_default();
        let frame = args["frameId"].as_u64().unwrap_or(0) as usize;
        if args["context"] != "repl" {
            let r = self.lookup(expression.trim(), frame);
            self.io.respond(
                request,
                r.map(|value| json!({ "result": value, "variablesReference": 0 })),
            )?;
            return Ok(Flow::Stay);
        }
        let reply = |result: &str| json!({ "result": result, "variablesReference": 0 });
        match std::mem::replace(&mut self.stop, Stop::Idle) {
            Stop::Idle => {
                let message = self.stop_message();
                self.io.respond(request, Err(message))?;
                Ok(Flow::Stay)
            }
            Stop::Paused => {
                self.stop = Stop::Paused;
                self.repl_command(request, expression.trim(), frame, &reply)
            }
            Stop::Failed(e) => {
                self.stop = Stop::Failed(e);
                self.repl_command(request, expression.trim(), frame, &reply)
            }
            Stop::AtStop(expect) => {
                let raw = expression.trim_end_matches(['\n', '\r']);
                let resume = match parse_answer(&expect, raw) {
                    Ok(Answer::Command) => {
                        self.stop = Stop::AtStop(expect);
                        let rest = raw.trim().strip_prefix(':').unwrap_or_default().trim();
                        return self.repl_command(request, rest, frame, &reply);
                    }
                    Ok(Answer::Advance) => Ok(Value::Unit),
                    Ok(Answer::Pick(i)) => Ok(Value::Int(i as i64)),
                    Ok(Answer::Return(v)) => Ok(v),
                    Ok(Answer::EndOfInput) => Err("run-event-input-ended".to_string()),
                    Ok(Answer::Other | Answer::Json(_)) => Err("run-unknown-input".to_string()),
                    Err(e) => Err(answer_error_message(self.loc, &expect, e)),
                };
                match resume {
                    Ok(value) => {
                        self.io.respond(request, Ok(reply("")))?;
                        let Some(l) = &mut self.launched else {
                            return Ok(Flow::Stay);
                        };
                        match resume_stop(&mut l.vm, &expect, value) {
                            Ok(()) => self.go(),
                            Err(e) => self.fail(&e),
                        }
                    }
                    Err(message) => {
                        self.stop = Stop::AtStop(expect);
                        let message = if message.starts_with("run-") {
                            self.loc.fmt(&message, None)
                        } else {
                            message
                        };
                        self.io.respond(request, Err(message))?;
                        Ok(Flow::Stay)
                    }
                }
            }
        }
    }

    /// A debugger command typed in the Debug Console.
    pub(super) fn repl_command(
        &mut self,
        request: &Json,
        line: &str,
        frame: usize,
        reply: &dyn Fn(&str) -> Json,
    ) -> io::Result<Flow> {
        let (name, arg) = match line.split_once(char::is_whitespace) {
            Some((n, a)) => (n, a.trim()),
            None => (line, ""),
        };
        let at_stop = matches!(self.stop, Stop::AtStop(_));
        if let Stop::Failed(_) = self.stop
            && (Motion::parse(name).is_some() || name == "set")
        {
            let message = self.msg("debug-failed");
            self.io.respond(request, Err(message))?;
            return Ok(Flow::Stay);
        }
        if let Some(motion) = Motion::parse(name) {
            self.last_motion = motion;
            self.dbg.set_mode(motion.mode());
            self.io.respond(request, Ok(reply("")))?;
            return if at_stop { Ok(Flow::Stay) } else { self.go() };
        }
        let result = self.text_command(name, arg, frame);
        self.io.respond(request, result.map(|t| reply(&t)))?;
        Ok(Flow::Stay)
    }

    pub(super) fn text_command(
        &mut self,
        name: &str,
        arg: &str,
        frame: usize,
    ) -> Result<String, String> {
        let not_stopped = self.stop_message();
        let Some(l) = &self.launched else {
            return Err(not_stopped);
        };
        let mut buf: Vec<u8> = Vec::new();
        match name {
            "bt" | "where" => {
                let frames = l.vm.call_stack().map_err(|_| not_stopped)?;
                for (i, f) in frames.iter().enumerate() {
                    let mark = if i == frame { '*' } else { ' ' };
                    let _ = writeln!(buf, "{mark}#{i} {}:{} ({})", f.module, f.line, f.name);
                }
            }
            "vars" | "v" | "print" | "p" => {
                let locals = l.vm.frame_variables(frame).map_err(|_| not_stopped)?;
                let others: Vec<_> = l.vm.variables().into_iter().filter(|v| !v.local).collect();
                let qualify = l.program.module_names().count() > 1;
                if name.starts_with('p') {
                    let one = locals
                        .iter()
                        .find(|v| v.name == arg)
                        .map(|v| (v, false))
                        .or_else(|| others.iter().find(|v| v.name == arg).map(|v| (v, qualify)));
                    let Some((v, q)) = one else {
                        return Err(self.lookup_failure(arg));
                    };
                    let _ = write_vars(&mut buf, std::slice::from_ref(v), q);
                } else {
                    let _ = write_vars(&mut buf, &locals, false);
                    let _ = write_vars(&mut buf, &others, qualify);
                }
            }
            "list" | "l" => {
                let frames = l.vm.call_stack().map_err(|_| not_stopped)?;
                let f = frames.get(frame).ok_or_else(|| self.stop_message())?;
                let file = l.files.iter().find(|x| x.module == f.module);
                let source = file.map(|x| x.source.as_str()).unwrap_or_default();
                let first = f.line.saturating_sub(5).max(1);
                for (n, text) in (first..=f.line + 5).zip(source.lines().skip(first as usize - 1)) {
                    let mark = if n == f.line { "=>" } else { "  " };
                    let _ = writeln!(buf, "{mark} {n} | {text}");
                }
            }
            other => {
                let mut a = FluentArgs::new();
                a.set("command", other.to_string());
                return Err(self.loc.fmt("debug-unknown-command", Some(&a)));
            }
        }
        Ok(String::from_utf8_lossy(&buf).trim_end().to_string())
    }

    pub(super) fn lookup_failure(&self, name: &str) -> String {
        self.loc
            .fmt("debug-var-unknown", Some(&one_arg("text", name)))
    }

    /// The value of a variable by name, or else of an expression (watch and hover).
    pub(super) fn lookup(&self, text: &str, frame: usize) -> Result<String, String> {
        if let Some(v) = self.find(text, frame)? {
            return Ok(v.to_repl_text());
        }
        let not_stopped = self.stop_message();
        let Some(l) = &self.launched else {
            return Err(not_stopped);
        };
        match l
            .vm
            .evaluate_cached(&mut self.eval_cache.borrow_mut(), frame, text)
        {
            Ok(e) => Ok(e.value.to_repl_text()),
            Err(EvalError::Misuse(_)) => Err(not_stopped),
            Err(EvalError::Runtime(e)) => Err(vm_error_message(self.loc, &e)),
            Err(_) if is_plain_name(text) => Err(self.lookup_failure(text)),
            Err(_) => Err(self
                .loc
                .fmt("debug-set-bad-value", Some(&one_arg("text", text)))),
        }
    }

    /// The value of a variable visible in the frame: a local, a module variable, or a host variable.
    pub(super) fn find(&self, name: &str, frame: usize) -> Result<Option<Value>, String> {
        let not_stopped = self.stop_message();
        let Some(l) = &self.launched else {
            return Err(not_stopped);
        };
        let locals = l.vm.frame_variables(frame).map_err(|_| not_stopped)?;
        let found = locals.into_iter().find(|v| v.name == name).or_else(|| {
            l.vm.variables().into_iter().find(|v| {
                !v.local
                    && (v.name == name
                        || v.module
                            .as_deref()
                            .is_some_and(|m| format!("{m}::{}", v.name) == name))
            })
        });
        Ok(found.map(|v| v.value))
    }

    /// Decides the condition of a breakpoint at the innermost frame.
    pub(super) fn check(&self, condition: &Condition) -> Result<bool, String> {
        condition
            .eval(&|name| self.find(name, 0).ok().flatten(), &|text| {
                let Some(l) = &self.launched else {
                    return Err(CondError::Failed(self.stop_message()));
                };
                l.vm.evaluate_cached(&mut self.eval_cache.borrow_mut(), 0, text)
                    .map(|e| e.value)
                    .map_err(|e| CondError::Failed(eval_failure(self.loc, &e, text)))
            })
            .map_err(|e| match e {
                CondError::Unknown(name) => self.lookup_failure(&name),
                CondError::Type => self.msg("dap-condition-type"),
                CondError::Failed(message) => message,
            })
    }
}
