//! Scripts and text tables loaded as assets, and switching the table while running.

use super::*;

// @spec: bevy-plugin.script bevy-assets.script-loader
#[test]
fn a_script_file_is_loaded_as_an_asset_and_runs() {
    let dir = std::env::temp_dir().join(format!("yomi-bevy-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.script.yomi"),
        "label start {\n    ファイルから。\n    end\n}\n",
    )
    .unwrap();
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
        .script("main.script.yomi")
        .immediate(["ui::say"]),
    )
    .add_systems(Update, collect.after(YomiSet));
    app.world_mut().spawn(YomiRunner::new());
    for _ in 0..200 {
        frame(&mut app, 0.0);
        if !seen(&app).ended.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(seen(&app).ended.len(), 1);
    assert_eq!(
        seen(&app).commands[0].args,
        [Value::Str("ファイルから。".to_string().into())]
    );
    std::fs::remove_dir_all(&dir).ok();
}

const LOCALIZED: &str =
    "label start {\n    朝 #a\n    let n = @ui::ask(\"数は？\")\n    答え：${n} #b\n    end\n}\n";

fn table(entries: &[(&str, &str)]) -> YomiTexts {
    let mut t = yomi_core::TextTable::new("en");
    for (k, v) in entries {
        t.insert(*k, *v).unwrap();
    }
    YomiTexts { table: t }
}

fn add_texts(app: &mut App, texts: YomiTexts) -> Handle<YomiTexts> {
    app.world_mut()
        .resource_mut::<Assets<YomiTexts>>()
        .add(texts)
}

#[derive(Resource, Default)]
struct Applied(Vec<Result<(), String>>);

fn collect_applied(mut applied: ResMut<Applied>, mut r: MessageReader<YomiTextsApplied>) {
    applied.0.extend(r.read().map(|m| m.result.clone()));
}

/// `ui::say` waits for the game, so a plain line is a stop whose body the table can change.
fn texts_app(source: &str) -> App {
    let mut app = build_app(source, &[]);
    app.init_resource::<Applied>()
        .add_systems(Update, collect_applied.after(YomiSet));
    app
}

// @spec: bevy-texts.switch-while-stopped bevy-texts.asset
#[test]
fn a_stopped_body_is_sent_again_when_the_table_changes_it() {
    let mut app = texts_app(LOCALIZED);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    assert_eq!(text_of(&seen(&app).commands[0]), "朝");
    let en = add_texts(&mut app, table(&[("main::start#a", "Morning")]));
    send(
        &mut app,
        YomiSetTexts {
            runner,
            texts: Some(en),
        },
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), 2);
    assert_eq!(text_of(&seen(&app).commands[1]), "Morning");
    assert_eq!(app.world().resource::<Applied>().0, [Ok(())]);
    // The same table again changes nothing
    let again = add_texts(&mut app, table(&[("main::start#a", "Morning")]));
    send(
        &mut app,
        YomiSetTexts {
            runner,
            texts: Some(again),
        },
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), 2);
    // Back to the originals
    send(
        &mut app,
        YomiSetTexts {
            runner,
            texts: None,
        },
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), 3);
    assert_eq!(text_of(&seen(&app).commands[2]), "朝");
}

#[test]
fn a_command_without_a_body_is_not_sent_again() {
    let mut app = texts_app(LOCALIZED);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    send(&mut app, YomiResume::unit(runner));
    frame(&mut app, 0.0);
    assert_eq!(text_of(seen(&app).commands.last().unwrap()), "数は？");
    let count = seen(&app).commands.len();
    let en = add_texts(&mut app, table(&[("main::start#a", "Morning")]));
    send(
        &mut app,
        YomiSetTexts {
            runner,
            texts: Some(en),
        },
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).commands.len(), count);
}

// @spec: bevy-texts.one-table
#[test]
fn the_table_applies_to_the_stops_after_the_switch() {
    let mut app = texts_app("label start {\n    朝 #a\n    夜 #b\n    end\n}\n");
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    let en = add_texts(&mut app, table(&[("main::start#b", "Night")]));
    send(
        &mut app,
        YomiSetTexts {
            runner,
            texts: Some(en),
        },
    );
    frame(&mut app, 0.0);
    send(&mut app, YomiResume::unit(runner));
    frame(&mut app, 0.0);
    assert_eq!(text_of(seen(&app).commands.last().unwrap()), "Night");
}

// @spec: bevy-texts.wait-loaded
#[test]
fn a_table_that_cannot_be_set_keeps_the_previous_one() {
    let mut app = texts_app(LOCALIZED);
    let runner = spawn(&mut app);
    frame(&mut app, 0.0);
    let good = add_texts(&mut app, table(&[("main::start#a", "Morning")]));
    send(
        &mut app,
        YomiSetTexts {
            runner,
            texts: Some(good),
        },
    );
    frame(&mut app, 0.0);
    // `${5}` is more than the originals hold
    let bad = add_texts(&mut app, table(&[("main::start#a", "Bad ${5}")]));
    send(
        &mut app,
        YomiSetTexts {
            runner,
            texts: Some(bad),
        },
    );
    frame(&mut app, 0.0);
    let applied = &app.world().resource::<Applied>().0;
    assert_eq!(applied.len(), 2);
    assert!(applied[0].is_ok() && applied[1].is_err());
    assert_eq!(seen(&app).commands.len(), 2);
    assert_eq!(text_of(seen(&app).commands.last().unwrap()), "Morning");
}

// @spec: bevy-texts.one-table bevy-texts.wait-loaded
#[test]
fn a_runner_started_with_a_table_uses_it_from_the_first_stop() {
    let mut app = texts_app(LOCALIZED);
    let en = add_texts(&mut app, table(&[("main::start#a", "Morning")]));
    app.world_mut().spawn(YomiRunner::new().seed(1).texts(en));
    frame(&mut app, 0.0);
    assert_eq!(text_of(&seen(&app).commands[0]), "Morning");
    assert_eq!(seen(&app).commands.len(), 1);
}

// @spec: bevy-texts.file-changed
#[test]
fn a_changed_table_file_is_set_again() {
    let mut app = texts_app(LOCALIZED);
    let en = add_texts(&mut app, table(&[("main::start#a", "Morning")]));
    app.world_mut()
        .spawn(YomiRunner::new().seed(1).texts(en.clone()));
    frame(&mut app, 0.0);
    app.world_mut()
        .resource_mut::<Assets<YomiTexts>>()
        .insert(&en, table(&[("main::start#a", "Good morning")]))
        .unwrap();
    frame(&mut app, 0.0);
    frame(&mut app, 0.0);
    assert_eq!(text_of(seen(&app).commands.last().unwrap()), "Good morning");
}

// @spec: bevy-texts.after-reload-load
#[test]
fn the_table_stays_after_a_reload_and_a_load() {
    let mut app = texts_app(LOCALIZED);
    let en = add_texts(&mut app, table(&[("main::start#a", "Morning")]));
    let runner = app
        .world_mut()
        .spawn(YomiRunner::new().seed(1).texts(en))
        .id();
    frame(&mut app, 0.0);
    // A reload with an unchanged text keeps the translation and sends nothing again
    set_source(&mut app, &format!("{LOCALIZED}\n"));
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).reloaded, [Ok(())]);
    assert_eq!(seen(&app).commands.len(), 1);
    // A load: the stop comes with the translation
    let bytes = app
        .world()
        .entity(runner)
        .get::<YomiRunner>()
        .unwrap()
        .save()
        .unwrap();
    app.world_mut()
        .entity_mut(runner)
        .get_mut::<YomiRunner>()
        .unwrap()
        .load(bytes);
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).loaded, [Ok(())]);
    assert_eq!(text_of(seen(&app).commands.last().unwrap()), "Morning");
}
