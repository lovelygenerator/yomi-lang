//! The play tools (`play_*`).

use super::*;

#[tool_router(router = play_router, vis = "pub")]
impl Server {
    /// Start an interactive play of a Yomi script in a sandbox: run it to the first place that needs an answer (a choice,
    /// input::*, event::wait, or a command of `decls`) and return the ID of that state. Lines shown on the way are collected
    #[tool(name = "play_start")]
    async fn play_start(
        &self,
        Parameters(p): Parameters<PlayStartParams>,
    ) -> Result<Json<PlayStepResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let decls = match &p.decls {
            Some(path) => Some(std::fs::read_to_string(path).map_err(|e| {
                self.invalid(
                    "mcp-error-decls-read",
                    &[("path", path.clone()), ("reason", e.to_string())],
                )
            })?),
            None => None,
        };
        let base = play::PlayState {
            settings: crate::project::SandboxSettings {
                step_rate: self.project_of(&p.path)?.and_then(|p| p.step_rate),
                ..Default::default()
            },
            entry: files[entry].module.clone(),
            scripts: std::sync::Arc::new(scripts_of(&files)),
            modules: std::sync::Arc::new(files.into_iter().map(|f| (f.module, f.source)).collect()),
            decls: decls.map(std::sync::Arc::new),
            save: Vec::new(),
            persistent: Vec::new(),
            store: Vec::new(),
        };
        let job = play::Job::Start {
            seed: p.seed,
            start: p.start,
            args: json_args(p.args),
        };
        let (result, timed_out) = self.play_job(&base, &job).await?;
        Ok(Json(self.play_step(&base, result, timed_out)))
    }

    /// Answer the stop of a play state and run on to the next place that needs an answer. Returns a new state ID; the
    /// given state is unchanged, so answering an older state tries another branch
    #[tool(name = "play_answer")]
    async fn play_answer(
        &self,
        Parameters(p): Parameters<PlayAnswerParams>,
    ) -> Result<Json<PlayStepResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Answer {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
            store: play::encode(&base.store),
            answer: p.answer,
        };
        let (result, timed_out) = self.play_job(&base, &job).await?;
        Ok(Json(self.play_step(&base, result, timed_out)))
    }

    /// Show where a play state is stopped, the call stack with its local variables, and the module variables
    #[tool(name = "play_inspect")]
    async fn play_inspect(
        &self,
        Parameters(p): Parameters<PlayStateParams>,
    ) -> Result<Json<PlayInspectResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Inspect {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
        };
        let (result, timed_out) = self.play_job(&base, &job).await?;
        if timed_out || result.error.is_some() {
            let reason = result.error.unwrap_or_else(|| "timed out".into());
            return Err(self.invalid("mcp-error-spawn", &[("reason", reason)]));
        }
        Ok(Json(PlayInspectResult {
            stop: result.stop,
            frames: result.frames.unwrap_or_default(),
            globals: result.globals.unwrap_or_default(),
        }))
    }

    /// Evaluate an expression in the environment of a frame of a play state (the state is unchanged)
    #[tool(name = "play_eval")]
    async fn play_eval(
        &self,
        Parameters(p): Parameters<PlayEvalParams>,
    ) -> Result<Json<PlayEvalResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Eval {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
            expr: p.expr,
            frame: p.frame.unwrap_or(0),
        };
        let (result, timed_out) = self.play_job(&base, &job).await?;
        let error = if timed_out {
            Some("timed out".to_string())
        } else {
            result.error
        };
        Ok(Json(PlayEvalResult {
            value: result.value,
            ty: result.ty,
            error,
        }))
    }

    /// Write the value of an expression to a variable of a play state, and return a new state ID with the variable
    /// written (the given state is unchanged)
    #[tool(name = "play_set")]
    async fn play_set(
        &self,
        Parameters(p): Parameters<PlaySetParams>,
    ) -> Result<Json<PlaySetResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Set {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
            store: play::encode(&base.store),
            name: p.name,
            expr: p.expr,
            frame: p.frame.unwrap_or(0),
        };
        let (result, timed_out) = self.play_job(&base, &job).await?;
        let (Some(value), Some(ty)) = (result.value.clone(), result.ty.clone()) else {
            let reason = match (timed_out, &result.error) {
                (true, _) => "timed out".to_string(),
                (_, Some(e)) => e.clone(),
                _ => String::new(),
            };
            return Err(self.invalid("mcp-error-spawn", &[("reason", reason)]));
        };
        let step = self.play_step(&base, result, timed_out);
        let state = step.state.ok_or_else(|| {
            self.invalid(
                "mcp-error-spawn",
                &[("reason", step.error.unwrap_or_default())],
            )
        })?;
        Ok(Json(PlaySetResult { state, value, ty }))
    }

    /// Return the save and the persistent data of a play state in base64, for a host to load
    #[tool(name = "play_export")]
    async fn play_export(
        &self,
        Parameters(p): Parameters<PlayStateParams>,
    ) -> Result<Json<PlayExportResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        Ok(Json(PlayExportResult {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
        }))
    }
}
