//! The tools of sleeping runs (`runs_*`, section 6.11). Each runs `yomi runs <subcommand> --json` in a child process on a
//! store on this machine. Their doc comments are the tool descriptions.

use super::*;

/// What every `runs_*` tool takes.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunsCommonParams {
    /// Path of the entry script file on this machine; defaults to `modules.entry` of the `yomi.toml` found from the
    /// current directory
    pub path: Option<String>,
    /// Directory to search for modules; defaults to the directory of the script
    pub root: Option<String>,
    /// Path of a declaration file on this machine whose commands are added to the built-in registry (such as the host's
    /// `agent::task`)
    pub decls: Option<String>,
    /// Directory of the store on this machine (created if absent); defaults to `runs.store` of `yomi.toml`
    pub store: Option<String>,
}

/// The arguments of `runs_start`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunsStartParams {
    #[serde(flatten)]
    pub common: RunsCommonParams,
    /// Name of the new run
    pub id: String,
    /// Label to start from (a label name or module.label)
    pub start: Option<String>,
}

/// The arguments of `runs_list`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunsListParams {
    #[serde(flatten)]
    pub common: RunsCommonParams,
    /// Only the runs in this state: `waiting`, `ended`, `failed` or `quarantined`
    pub state: Option<String>,
    /// Only the runs with a flow waiting at this command (such as `agent::task`)
    pub command: Option<String>,
}

/// The arguments of the tools that take one run (`runs_show`, `runs_log`, `runs_replay`).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunsIdParams {
    #[serde(flatten)]
    pub common: RunsCommonParams,
    /// Name of the run
    pub id: String,
}

/// The arguments of `runs_answer`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunsAnswerParams {
    #[serde(flatten)]
    pub common: RunsCommonParams,
    /// Name of the run
    pub id: String,
    /// The answer: a JSON value of the return type of the command the flow waits at (a choice is the number of the
    /// option, from 0)
    pub answer: serde_json::Value,
    /// The flow to answer (`fiber` of the wait); may be left out when only one flow waits for an answer
    pub fiber: Option<u32>,
}

/// The arguments of `runs_deliver`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunsDeliverParams {
    #[serde(flatten)]
    pub common: RunsCommonParams,
    /// Name of the event (such as `approve`)
    pub name: String,
    /// Data of the event (empty if absent)
    pub data: Option<String>,
    /// Only this run; without it, every run waiting for the event
    pub to: Option<String>,
}

/// The arguments of `runs_tick`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunsTickParams {
    #[serde(flatten)]
    pub common: RunsCommonParams,
    /// Time to compare the limits with (UNIX time in milliseconds); defaults to the clock
    pub now: Option<u64>,
}

/// The result of a `runs_*` tool.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct RunsResult {
    /// The JSON that `yomi runs … --json` printed (for `runs_log`, the array of the journal entries); null on failure
    pub result: serde_json::Value,
    /// Standard error (errors, in the display language of the server)
    pub stderr: String,
    /// Exit code (0 success, 1 failure or a replay that differs, 2 argument error); null when it was killed
    pub exit_code: Option<i32>,
    /// True when the time limit was exceeded and the child was killed
    pub timed_out: bool,
}

impl Server {
    /// Runs `yomi runs <sub> <args> --json` with the common options.
    async fn runs_child(
        &self,
        sub: &str,
        common: &RunsCommonParams,
        rest: Vec<String>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        let mut args = vec!["runs".to_string(), sub.to_string(), "--json".to_string()];
        // The tools neither fetch dependencies nor write `yomi.lock`
        args.extend(["--offline".to_string(), "--locked".to_string()]);
        for (flag, value) in [
            ("--script", &common.path),
            ("--root", &common.root),
            ("--decls", &common.decls),
            ("--store", &common.store),
        ] {
            if let Some(v) = value {
                args.push(flag.to_string());
                args.push(v.clone());
            }
        }
        args.extend(rest);
        args.push("--lang".into());
        args.push(self.loc.lang().to_string());
        let spawn =
            |e: std::io::Error| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]);
        let exe = std::env::current_exe().map_err(spawn)?;
        let cwd = std::env::current_dir().map_err(spawn)?;
        let out = sandbox::run_in(&exe, &args, &cwd, &sandbox::Limits::default())
            .await
            .map_err(spawn)?;
        let text = out.stdout.trim();
        let result = if sub == "log" {
            serde_json::Value::Array(
                text.lines()
                    .filter_map(|l| serde_json::from_str(l).ok())
                    .collect(),
            )
        } else {
            serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
        };
        Ok(Json(RunsResult {
            result,
            stderr: out.stderr,
            exit_code: out.exit_code,
            timed_out: out.timed_out,
        }))
    }
}

#[tool_router(router = runs_router, vis = "pub")]
impl Server {
    /// Start a sleeping run of a Yomi script in a store on this machine and advance it to its first wait. Stop points that
    /// return a value (the host's commands such as `agent::task`, choices, input::*) wait on the task board until
    /// `runs_answer`; `event::wait` waits for `runs_deliver`
    #[tool(name = "runs_start")]
    async fn runs_start(
        &self,
        Parameters(p): Parameters<RunsStartParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        let mut rest = vec!["--id".to_string(), p.id];
        if let Some(s) = p.start {
            rest.extend(["--start".to_string(), s]);
        }
        self.runs_child("start", &p.common, rest).await
    }

    /// List the runs of a store and what each flow waits for (the task board): the command, its arguments, the stable ID
    /// of the stop point (`key`) and the flow (`fiber`). Pick the requests of your role here
    #[tool(name = "runs_list")]
    async fn runs_list(
        &self,
        Parameters(p): Parameters<RunsListParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        let mut rest = Vec::new();
        if let Some(s) = p.state {
            rest.extend(["--state".to_string(), s]);
        }
        if let Some(c) = p.command {
            rest.extend(["--command".to_string(), c]);
        }
        self.runs_child("list", &p.common, rest).await
    }

    /// Show one run of a store and the stop points its flows wait at
    #[tool(name = "runs_show")]
    async fn runs_show(
        &self,
        Parameters(p): Parameters<RunsIdParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        self.runs_child("show", &p.common, vec![p.id]).await
    }

    /// Answer a flow of a run that waits at a stop point (such as a request `agent::task`) with a JSON value of the
    /// command's return type, and advance the run to its next wait
    #[tool(name = "runs_answer")]
    async fn runs_answer(
        &self,
        Parameters(p): Parameters<RunsAnswerParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        let mut rest = vec![p.id, p.answer.to_string()];
        if let Some(f) = p.fiber {
            rest.extend(["--fiber".to_string(), f.to_string()]);
        }
        self.runs_child("answer", &p.common, rest).await
    }

    /// Deliver an event (such as a person's `approve`) to the runs waiting for it with `event::wait`
    #[tool(name = "runs_deliver")]
    async fn runs_deliver(
        &self,
        Parameters(p): Parameters<RunsDeliverParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        let mut rest = vec![p.name];
        if let Some(d) = p.data {
            rest.push(d);
        }
        if let Some(t) = p.to {
            rest.extend(["--to".to_string(), t]);
        }
        self.runs_child("deliver", &p.common, rest).await
    }

    /// Resume the runs of a store whose time limit has come
    #[tool(name = "runs_tick")]
    async fn runs_tick(
        &self,
        Parameters(p): Parameters<RunsTickParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        let mut rest = Vec::new();
        if let Some(n) = p.now {
            rest.extend(["--now".to_string(), n.to_string()]);
        }
        self.runs_child("tick", &p.common, rest).await
    }

    /// Return the journal of a run: where it stopped, what it was answered and by whom, and what it emitted, in order
    #[tool(name = "runs_log")]
    async fn runs_log(
        &self,
        Parameters(p): Parameters<RunsIdParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        self.runs_child("log", &p.common, vec![p.id]).await
    }

    /// Run the current script with the answers of the journal of a run, and tell whether it stops at the same places
    /// (`same`), or the first entry that differs. Use it after changing a flow
    #[tool(name = "runs_replay")]
    async fn runs_replay(
        &self,
        Parameters(p): Parameters<RunsIdParams>,
    ) -> Result<Json<RunsResult>, ErrorData> {
        self.runs_child("replay", &p.common, vec![p.id]).await
    }
}
