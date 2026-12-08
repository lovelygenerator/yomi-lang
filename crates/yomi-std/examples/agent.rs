//! The host of an AI agent (`examples/agent/agent.script.yomi`). The script decides the steps; the host answers its stop
//! commands: the user's request, the LLM, the tools, and the user's approval before sending.
//!
//! - The LLM is a stand-in that returns fixed replies, so the example runs offline. A real host calls its LLM's API at
//!   `llm.ask` and resumes the script with the reply.
//! - A watchdog thread interrupts a run that takes too long (the VM does not read the clock).
//! - While the script waits for the approval, the host saves it. The approval may come after the process restarted.
//!
//! `cargo run -p yomi-std --example agent`

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use yomi_core::{
    CompileOptions, Identity, Input, InterruptHandle, IntoValue, Program, Registry, Source, Sugar,
    Value, Vm, VmConfig, VmError, Yield, compile,
};
use yomi_std::event::Outcome;

/// The registry: the standard packages, a line said by a character, and the agent's commands.
pub fn registry() -> Result<Registry, Box<dyn std::error::Error>> {
    let mut reg = Registry::new();
    reg.stop::<(Option<Identity>, String), ()>("ui::say_as")?;
    reg.stop::<(), String>("agent::request")?;
    reg.stop::<(String,), String>("llm::ask")?;
    reg.stop::<(String,), String>("tool::search")?;
    reg.stop::<(String,), String>("tool::calc")?;
    reg.stop::<(String,), String>("tool::send")?;
    yomi_std::register_all(&mut reg)?;
    reg.bind(Sugar::Quote, "ui::say_as")?;
    Ok(reg)
}

/// A stand-in for the LLM: the reply depends only on the tool results in the history.
fn fake_llm(history: &str) -> String {
    let tools = history.matches(r#""role":"tool""#).count();
    match tools {
        0 => r#"{"tool":"search","input":"来週の東京の天気"}"#,
        1 => r#"{"tool":"calc","input":"3 * 1200"}"#,
        2 => r#"{"tool":"send","input":"チームへ：来週は雨の予報です。傘の予算は 3600 円です。"}"#,
        _ if history.contains("送信しました") => {
            r#"{"answer":"天気を調べ、予算を計算して、チームに知らせました。"}"#
        }
        _ => r#"{"answer":"天気と予算は調べましたが、チームへの連絡は取りやめました。"}"#,
    }
    .to_string()
}

/// Runs `vm.run()` with a time limit: a watchdog thread interrupts it if it does not stop in time.
pub fn run_with_deadline(
    vm: &mut Vm<'_>,
    handle: &InterruptHandle,
    limit: Duration,
) -> Result<Yield, VmError> {
    let (done, wait) = mpsc::channel::<()>();
    let watchdog = {
        let handle = handle.clone();
        thread::spawn(move || {
            if wait.recv_timeout(limit).is_err() {
                handle.interrupt();
            }
        })
    };
    let result = vm.run();
    let _ = done.send(());
    let _ = watchdog.join();
    // The request stays until it is reset, so the next run is not interrupted by this one.
    handle.reset();
    result
}

/// What happened in one run of the agent.
#[derive(Debug, Default)]
pub struct Transcript {
    /// The lines the agent said.
    pub said: Vec<String>,
    /// The tools used, as `name: input`.
    pub tools: Vec<String>,
    /// What was sent.
    pub sent: Vec<String>,
}

/// Runs the agent for `request`. `approval` is the event that answers the approval (`None`: it never comes and the
/// wait times out). `limit` is the time limit of each run between two stops.
pub fn run(
    program: &Program,
    reg: &Registry,
    request: &str,
    approval: Option<(&str, &str)>,
    limit: Duration,
) -> Result<Transcript, Box<dyn std::error::Error>> {
    let handle = InterruptHandle::new();
    let config = VmConfig::default().interrupt(handle.clone());
    let mut vm = Vm::new(program, reg, config.clone())?;
    let mut t = Transcript::default();
    loop {
        let Yield::Stop { command, args, .. } = run_with_deadline(&mut vm, &handle, limit)? else {
            return Ok(t);
        };
        let arg = |i: usize| match args.get(i) {
            Some(Value::Str(s)) => s.to_string(),
            _ => String::new(),
        };
        let answer = match reg.command(command).name.as_str() {
            "ui::say_as" => {
                t.said.push(arg(1));
                Value::Unit
            }
            "agent::request" => Value::Str(request.into()),
            "llm::ask" => Value::Str(fake_llm(&arg(0)).into()),
            name @ ("tool::search" | "tool::calc") => {
                t.tools.push(format!("{name}: {}", arg(0)));
                Value::Str(
                    match name {
                        "tool::search" => "来週の東京は、月曜から水曜まで雨の予報",
                        _ => "3600",
                    }
                    .into(),
                )
            }
            "tool::send" => {
                t.sent.push(arg(0));
                Value::Str("送信しました".into())
            }
            "event::wait" => {
                // The approval may take a day. Save, and resume from the save when the user answers.
                let bytes = vm.save()?;
                // ... the process may exit here ...
                let (loaded, _report) = Vm::load(program, reg, config.clone(), &bytes)?;
                vm = loaded;
                match approval {
                    Some((name, data)) => Outcome::Arrived(name.into(), data.into()).into_value(),
                    None => Outcome::TimedOut.into_value(),
                }
            }
            other => return Err(format!("unknown command {other}").into()),
        };
        vm.resume(Input::Return(answer))?;
    }
}

/// Compiles the agent's script.
pub fn compile_agent(source: &str, reg: &Registry) -> Result<Program, Box<dyn std::error::Error>> {
    // `agent.script.yomi` is a script file (quote lines)
    let (program, _warnings) = compile(
        &[Source::script("agent", source)],
        reg,
        &CompileOptions::default(),
    )
    .map_err(|d| format!("{d:?}"))?;
    Ok(program)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/agent/agent.script.yomi");
    let source = std::fs::read_to_string(path)?;
    let reg = registry()?;
    let program = compile_agent(&source, &reg)?;
    let t = run(
        &program,
        &reg,
        "来週の天気を調べて、傘の予算をチームに知らせて",
        Some(("approve", "")),
        Duration::from_secs(1),
    )?;
    for tool in &t.tools {
        println!("[tool] {tool}");
    }
    for line in &t.said {
        println!("エージェント{line}");
    }
    for sent in &t.sent {
        println!("[sent] {sent}");
    }
    Ok(())
}
