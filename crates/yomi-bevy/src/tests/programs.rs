//! Named programs: choosing, reloading, replacing and adding them at run time.

use super::*;

/// Two programs apart from each other, and no default one.
fn two_programs(a: &str, b: &str) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(
            YomiPlugin::new(|reg| {
                reg.stop::<(String,), ()>("ui::say")?;
                reg.bind(Sugar::Plain, "ui::say")?;
                Ok(())
            })
            .program("a", ["a.script.yomi"])
            .program("b", ["b.script.yomi"])
            .immediate(["ui::say"]),
        )
        .add_systems(Update, collect.after(YomiSet));
    set_program_source(&mut app, "a", a);
    set_program_source(&mut app, "b", b);
    app
}

const A: &str = "label start {\n    あ\n    @ui::say(\"待つ\")\n    end\n}\n";

const B: &str = "label start {\n    い\n    end\n}\n";

// @spec: bevy-runner.program bevy-assets.programs bevy-plugin.program
#[test]
fn each_runner_runs_the_program_it_chose() {
    let mut app = two_programs(A, B);
    app.world_mut()
        .spawn(YomiRunner::new().program("a").seed(1));
    app.world_mut()
        .spawn(YomiRunner::new().program("b").seed(1));
    frame(&mut app, 0.0);
    let texts: Vec<String> = seen(&app).commands.iter().map(text_of).collect();
    assert_eq!(texts, ["あ", "待つ", "い"]);
    assert_eq!(seen(&app).ended.len(), 2);
}

// @spec: bevy-assets.programs
#[test]
fn a_program_compiles_and_reloads_apart_from_the_others() {
    let mut app = two_programs(
        "use std::flow\nlabel start {\n    @flow::wait(10.0)\n    end\n}\n",
        "use std::flow\nlabel start {\n    @flow::wait(10.0)\n    end\n}\n",
    );
    app.world_mut()
        .spawn(YomiRunner::new().program("a").seed(1));
    app.world_mut()
        .spawn(YomiRunner::new().program("b").seed(1));
    frame(&mut app, 0.0);
    // A broken source in `b` only reports the diagnostics of `b`
    set_program_source(&mut app, "b", "label start {\n    ???\n");
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).diagnostic_programs, ["b"]);
    assert!(seen(&app).reloaded.is_empty());
    // A change of `b` reloads only the runner of `b`
    set_program_source(
        &mut app,
        "b",
        "use std::flow\nlabel start {\n    @flow::wait(10.0)\n    うしろ\n    end\n}\n",
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).reloaded, [Ok(())]);
}

// @spec: bevy-runner.program
#[test]
fn a_runner_of_an_unknown_program_fails() {
    let mut app = two_programs(A, B);
    app.world_mut()
        .spawn(YomiRunner::new().program("nope").seed(1));
    // The default program has no scripts in this app
    app.world_mut().spawn(YomiRunner::new().seed(1));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).failed.len(), 2);
    assert!(seen(&app).failed[0].contains("unknown program `nope`"));
    assert!(seen(&app).failed[1].contains("default program"));
}

// @spec: bevy-plugin.program
#[test]
#[should_panic(expected = "defined twice")]
fn a_program_name_cannot_be_used_twice() {
    let _ = YomiPlugin::new(|_| Ok(()))
        .program("a", ["a.script.yomi"])
        .program("a", ["b.script.yomi"]);
}

fn program_arc(app: &App, name: &str) -> Option<std::sync::Arc<yomi_core::Program>> {
    app.world().resource::<YomiShared>().0.programs[name]
        .program
        .clone()
}

#[test]
fn a_replaced_program_is_freed_when_no_runner_uses_it() {
    let mut app = app(ASK);
    spawn(&mut app);
    frame(&mut app, 0.0);
    let old = std::sync::Arc::downgrade(&program_arc(&app, "").unwrap());
    set_source(&mut app, &ASK.replace("答え：", "結果："));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).reloaded, [Ok(())]);
    assert!(old.upgrade().is_none());
}

// @spec: bevy-reload.failure
#[test]
fn a_runner_whose_reload_failed_keeps_the_old_program() {
    let mut app = app(ASK);
    spawn(&mut app);
    frame(&mut app, 0.0);
    let old = std::sync::Arc::downgrade(&program_arc(&app, "").unwrap());
    // The stop point at `ui::ask` is gone from the new script
    set_source(
        &mut app,
        "label other {\n    end\n}\nlabel start {\n    end\n}\n",
    );
    frame(&mut app, 0.0);
    assert!(seen(&app).reloaded[0].is_err());
    assert!(old.upgrade().is_some());
}

/// An app that reads script files from a new directory, with the files `files` in it.
fn file_app(test: &str, files: &[(&str, &str)]) -> (App, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("yomi-bevy-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, source) in files {
        std::fs::write(dir.join(name), source).unwrap();
    }
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            file_path: dir.to_string_lossy().into_owned(),
            ..Default::default()
        },
    ))
    .insert_resource(Time::<Virtual>::default())
    .init_resource::<Seen>()
    .add_plugins(
        YomiPlugin::new(|reg| {
            reg.stop::<(String,), ()>("ui::say")?;
            reg.bind(Sugar::Plain, "ui::say")?;
            Ok(())
        })
        .program("base", ["base.script.yomi"])
        .immediate(["ui::say"]),
    )
    .add_systems(Update, collect.after(YomiSet));
    (app, dir)
}

/// Runs frames until `done` holds (the files load on other threads).
fn frames_until(app: &mut App, done: impl Fn(&Seen) -> bool) {
    for _ in 0..300 {
        frame(app, 0.0);
        if done(seen(app)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out");
}

fn add_program(app: &mut App, name: &str, paths: &[&str]) {
    send(
        app,
        YomiAddProgram {
            name: name.to_string(),
            paths: paths.iter().map(|p| p.to_string()).collect(),
        },
    );
}

const BASE: &str = "label start {\n    基本\n    end\n}\n";

const DLC: &str = "label start {\n    追加\n    end\n}\n";

// @spec: bevy-add-program.added bevy-add-program.message bevy-add-program.frame
#[test]
fn a_program_added_at_run_time_compiles_and_runs() {
    let (mut app, dir) = file_app(
        "added",
        &[("base.script.yomi", BASE), ("dlc.script.yomi", DLC)],
    );
    add_program(&mut app, "dlc", &["dlc.script.yomi"]);
    let runner = app
        .world_mut()
        .spawn(YomiRunner::new().program("dlc").seed(1))
        .id();
    frames_until(&mut app, |s| !s.ended.is_empty());
    assert_eq!(seen(&app).added, [("dlc".to_string(), Ok(()))]);
    assert!(seen(&app).failed.is_empty());
    assert_eq!(seen(&app).ended, [runner]);
    assert_eq!(
        seen(&app).commands[0].args,
        [Value::Str("追加".to_string().into())]
    );
    std::fs::remove_dir_all(&dir).ok();
}

// @spec: bevy-add-program.load-failure
#[test]
fn a_program_whose_file_cannot_be_read_gives_no_added_message() {
    let (mut app, dir) = file_app("unread", &[("base.script.yomi", BASE)]);
    add_program(&mut app, "dlc", &["nowhere.script.yomi"]);
    let runner = app
        .world_mut()
        .spawn(YomiRunner::new().program("dlc").seed(1))
        .id();
    for _ in 0..40 {
        frame(&mut app, 0.0);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(seen(&app).added.is_empty(), "{:?}", seen(&app).added);
    // The run that chose it waits and does not start
    assert!(seen(&app).commands.is_empty() && seen(&app).ended.is_empty());
    let _ = runner;
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_program_can_reuse_files_that_are_already_loaded() {
    let (mut app, dir) = file_app("reuse", &[("base.script.yomi", BASE)]);
    app.world_mut()
        .spawn(YomiRunner::new().program("base").seed(1));
    frames_until(&mut app, |s| !s.ended.is_empty());
    add_program(&mut app, "again", &["base.script.yomi"]);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).added, [("again".to_string(), Ok(()))]);
    std::fs::remove_dir_all(&dir).ok();
}

// @spec: bevy-add-program.rejected bevy-add-program.not-added
#[test]
fn a_program_that_cannot_be_added_is_refused_at_once() {
    let (mut app, dir) = file_app("refused", &[("base.script.yomi", BASE)]);
    add_program(&mut app, "", &["base.script.yomi"]);
    add_program(&mut app, "base", &["base.script.yomi"]);
    add_program(&mut app, "empty", &[]);
    frame(&mut app, 0.0);
    let added = &seen(&app).added;
    assert_eq!(added.len(), 3);
    assert!(added.iter().all(|(_, r)| r.is_err()), "{added:?}");
    assert!(added[1].1.as_ref().unwrap_err().contains("already defined"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_added_program_that_does_not_compile_stays_and_compiles_again() {
    let (mut app, dir) = file_app(
        "broken",
        &[
            ("base.script.yomi", BASE),
            (
                "bad.script.yomi",
                "label start {\n    @nothing::here()\n}\n",
            ),
        ],
    );
    add_program(&mut app, "bad", &["bad.script.yomi"]);
    frames_until(&mut app, |s| !s.added.is_empty());
    assert!(seen(&app).added[0].1.is_err());
    assert_eq!(seen(&app).diagnostic_programs, ["bad"]);
    // The other file may still be loading, and its event would gather the sources again
    while app.world().resource::<Assets<YomiScript>>().len() < 2 {
        frame(&mut app, 0.0);
        std::thread::sleep(Duration::from_millis(10));
    }
    frame(&mut app, 0.0);
    set_program_source(&mut app, "bad", DLC);
    let runner = app
        .world_mut()
        .spawn(YomiRunner::new().program("bad").seed(1))
        .id();
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).ended, [runner]);
    assert_eq!(seen(&app).added.len(), 1, "reported once");
    std::fs::remove_dir_all(&dir).ok();
}
