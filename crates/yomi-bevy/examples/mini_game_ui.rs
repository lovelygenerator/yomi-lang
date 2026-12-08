//! Plays `examples/mini-game` in a window with `bevy_ui`.
//!
//! `cargo run --example mini_game_ui --features window` (in `crates/yomi-bevy`)
//!
//! Space or Enter advances a line; at a choice, press the number. F5 saves to a slot and F9 loads from one (then 1 to 3
//! picks the slot, Escape cancels; the slots are files in the system's temporary directory). F2 switches between
//! Japanese and English (`en.texts`).
//! Text input and confirmations are answered with their defaults (there is no text field here).
//! The pictures and sounds are drawn from the state of the `image` and `audio` packages, not from the cues.
//! The panel on the right reads the script's variables and evaluates `quest::lines()` at each stop point.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use yomi_bevy::{
    YomiCommand, YomiDiagnostics, YomiEnded, YomiFailed, YomiLoaded, YomiPlugin, YomiResume,
    YomiRunner, YomiSet, YomiSetTexts, YomiTexts, YomiTextsApplied,
};
use yomi_core::{Identity, Sugar, Value, Vm, pending_stop};
use yomi_std::{audio::Audio, image::Image};

const FONT_FAMILIES: &str = "Yu Gothic, Meiryo, Hiragino Sans, Noto Sans CJK JP, sans-serif";
const VISIBLE_LINES: usize = 8;
const SLOTS: usize = 3;

#[derive(Component)]
struct ScreenText;

#[derive(Component)]
struct StatusText;

/// What the slot keys do.
#[derive(Clone, Copy, PartialEq)]
enum SlotMenu {
    Save,
    Load,
}

enum Waiting {
    Nothing,
    Advance(Entity),
    Choice(Entity, Vec<String>),
}

#[derive(Resource)]
struct Screen {
    lines: Vec<String>,
    waiting: Waiting,
    ended: bool,
    menu: Option<SlotMenu>,
    /// Counts the stops, so the panel is refreshed only when the script has moved.
    stops: usize,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            waiting: Waiting::Nothing,
            ended: false,
            menu: None,
            stops: 0,
        }
    }
}

/// The English table, and whether it is the one in use.
#[derive(Resource)]
struct English {
    texts: Handle<YomiTexts>,
    on: bool,
}

fn setup(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(English {
        texts: server.load("en.texts"),
        on: false,
    });
    commands.spawn(Camera2d);
    commands.spawn(YomiRunner::new().start("main::start").seed(7));
    commands.spawn((
        ScreenText,
        Text::new(""),
        TextFont {
            font: FontSource::families(FONT_FAMILIES),
            font_size: FontSize::Px(24.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: px(32),
            top: px(24),
            right: px(400),
            ..default()
        },
    ));
    commands.spawn((
        StatusText,
        Text::new(""),
        TextFont {
            font: FontSource::families(FONT_FAMILIES),
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.85, 0.9, 1.0)),
        Node {
            position_type: PositionType::Absolute,
            top: px(24),
            right: px(24),
            width: px(360),
            ..default()
        },
    ));
}

fn slot_path(slot: usize) -> std::path::PathBuf {
    std::env::temp_dir()
        .join("yomi-mini-game")
        .join(format!("slot{slot}.sav"))
}

/// One line about a slot: where its save is stopped (read without loading it).
fn slot_line(slot: usize) -> String {
    match std::fs::read(slot_path(slot)) {
        Ok(bytes) => match pending_stop(&bytes) {
            Ok(Some(stop)) => format!("[{slot}] {}", stop.label),
            _ => format!("[{slot}] ({} bytes)", bytes.len()),
        },
        Err(_) => format!("[{slot}] (empty)"),
    }
}

fn save_slot(runner: &YomiRunner, slot: usize) -> Result<usize, String> {
    let bytes = runner.save().map_err(|e| e.to_string())?;
    let path = slot_path(slot);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(bytes.len())
}

/// The script's state for the panel: module variables, and `quest::lines()` evaluated in the outermost frame (the `main`
/// module, which imports `quest`), so it works while a label of another module is running.
fn status_lines(vm: &Vm<'static>) -> Vec<String> {
    let mut out = Vec::new();
    for v in vm.variables() {
        let shown = match (v.module.as_deref(), v.name.as_str()) {
            (Some("shop"), "money") => Some("所持金"),
            (Some("chara"), "trust") => Some("信頼度"),
            (Some("main"), "turns") => Some("残りの行き先"),
            _ => None,
        };
        if let Some(label) = shown {
            out.push(format!("{label}: {}", v.value.to_text()));
        }
    }
    let outermost = vm.call_stack().map_or(0, |s| s.len().saturating_sub(1));
    if let Ok(e) = vm.evaluate(outermost, "quest::lines()")
        && let Value::List(lines) = &e.value
        && !lines.is_empty()
    {
        out.push(String::new());
        out.push("依頼".to_string());
        out.extend(lines.iter().map(Value::to_text));
    }
    out
}

#[derive(SystemParam)]
struct Reports<'w, 's> {
    loaded: MessageReader<'w, 's, YomiLoaded>,
    ended: MessageReader<'w, 's, YomiEnded>,
    failed: MessageReader<'w, 's, YomiFailed>,
    diagnostics: MessageReader<'w, 's, YomiDiagnostics>,
    applied: MessageReader<'w, 's, YomiTextsApplied>,
}

fn on_commands(
    mut commands: MessageReader<YomiCommand>,
    mut reports: Reports,
    mut resume: MessageWriter<YomiResume>,
    mut screen: ResMut<Screen>,
) {
    for l in reports.loaded.read() {
        // The plugin sends the waiting command again after a load
        screen.waiting = Waiting::Nothing;
        screen.ended = false;
        screen.lines.push(match &l.result {
            Ok(()) => "[load] ok".to_string(),
            Err(reason) => format!("[load] failed: {reason}"),
        });
    }
    for c in commands.read() {
        screen.stops += 1;
        match (c.command.as_str(), c.args.as_slice()) {
            ("ui::say", [Value::Str(text)]) => {
                show_line(&mut screen, c.runner, text.to_string());
            }
            ("ui::say_as", [who, Value::Str(text)]) => {
                // The body already holds its own quotation marks
                show_line(&mut screen, c.runner, format!("{}{}", speaker(who), text));
            }
            ("ui::choose", [Value::List(texts), _ids]) => {
                let options = texts.iter().map(Value::to_text).collect();
                screen.waiting = Waiting::Choice(c.runner, options);
            }
            ("input::text", [prompt, Value::Str(default), _]) => {
                screen
                    .lines
                    .push(format!("({} → {})", prompt.to_text(), default));
                resume.write(YomiResume::with(c.runner, Value::Str(default.clone())));
            }
            ("input::confirm", [prompt]) => {
                screen.lines.push(format!("({} → はい)", prompt.to_text()));
                resume.write(YomiResume::with(c.runner, Value::Bool(true)));
            }
            ("input::integer", [prompt, Value::Int(default), ..]) => {
                screen
                    .lines
                    .push(format!("({} → {})", prompt.to_text(), default));
                resume.write(YomiResume::with(c.runner, Value::Int(*default)));
            }
            _ => {}
        }
    }
    for a in reports.applied.read() {
        if let Err(reason) = &a.result {
            screen.lines.push(format!("[texts] failed: {reason}"));
        }
    }
    if reports.ended.read().next().is_some() {
        screen.ended = true;
    }
    for f in reports.failed.read() {
        screen.lines.push(format!("[error] {}", f.error));
    }
    for d in reports.diagnostics.read() {
        screen.lines.push(format!(
            "[compile error] {} diagnostic(s)",
            d.diagnostics.len()
        ));
    }
}

/// A line the runner is already waiting on comes again with another text (the language changed): replace it.
fn show_line(screen: &mut Screen, runner: Entity, line: String) {
    match (&screen.waiting, screen.lines.last_mut()) {
        (Waiting::Advance(e), Some(last)) if *e == runner => *last = line,
        _ => screen.lines.push(line),
    }
    screen.waiting = Waiting::Advance(runner);
}

fn speaker(who: &Value) -> String {
    match who {
        Value::Option(Some(inner)) => match &**inner {
            Value::Identity(identity) => identity.name.clone(),
            other => other.to_text(),
        },
        _ => String::new(),
    }
}

fn on_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<Screen>,
    mut resume: MessageWriter<YomiResume>,
    mut runners: Query<(Entity, &mut YomiRunner)>,
    mut english: ResMut<English>,
    mut set_texts: MessageWriter<YomiSetTexts>,
) {
    let slot_keys = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];
    if let Some(menu) = screen.menu {
        if keys.just_pressed(KeyCode::Escape) {
            screen.menu = None;
        }
        let picked = slot_keys.iter().position(|k| keys.just_pressed(*k));
        if let (Some(index), Some((_, mut runner))) = (picked, runners.iter_mut().next()) {
            let slot = index + 1;
            screen.menu = None;
            match menu {
                SlotMenu::Save => match save_slot(&runner, slot) {
                    Ok(n) => screen.lines.push(format!("[save] slot {slot}: {n} bytes")),
                    Err(reason) => screen.lines.push(format!("[save] failed: {reason}")),
                },
                SlotMenu::Load => match std::fs::read(slot_path(slot)) {
                    Ok(bytes) => runner.load(bytes),
                    Err(_) => screen.lines.push(format!("[load] slot {slot} is empty")),
                },
            }
        }
        // The digits pick a slot, not a choice
        return;
    }
    match &screen.waiting {
        Waiting::Advance(runner) => {
            if keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::Enter) {
                resume.write(YomiResume::unit(*runner));
                screen.waiting = Waiting::Nothing;
            }
        }
        Waiting::Choice(runner, options) => {
            let digits = [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
                KeyCode::Digit9,
            ];
            let picked = digits
                .iter()
                .take(options.len())
                .position(|k| keys.just_pressed(*k));
            if let Some(index) = picked {
                let line = format!("> {}", options[index]);
                resume.write(YomiResume::with(*runner, Value::Int(index as i64)));
                screen.waiting = Waiting::Nothing;
                screen.lines.push(line);
            }
        }
        Waiting::Nothing => {}
    }
    for (entity, _) in &mut runners {
        if keys.just_pressed(KeyCode::F2) {
            english.on = !english.on;
            set_texts.write(YomiSetTexts {
                runner: entity,
                texts: english.on.then(|| english.texts.clone()),
            });
        }
    }
    if keys.just_pressed(KeyCode::F5) {
        screen.menu = Some(SlotMenu::Save);
    }
    if keys.just_pressed(KeyCode::F9) {
        screen.menu = Some(SlotMenu::Load);
    }
}

fn render_status(
    screen: Res<Screen>,
    runners: Query<&YomiRunner>,
    mut text: Single<&mut Text, With<StatusText>>,
    mut seen: Local<Option<usize>>,
) {
    if *seen == Some(screen.stops) {
        return;
    }
    let Some(vm) = runners.iter().next().and_then(YomiRunner::vm) else {
        return;
    };
    *seen = Some(screen.stops);
    text.0 = status_lines(vm).join("\n");
}

fn render(
    screen: Res<Screen>,
    runners: Query<&YomiRunner>,
    mut text: Single<&mut Text, With<ScreenText>>,
) {
    let mut out = String::new();
    if let Some(vm) = runners.iter().next().and_then(YomiRunner::vm) {
        if let Some(audio) = vm.package_state::<Audio>() {
            for c in &audio.channels {
                out.push_str(&format!("♪ {}: {}  ", c.channel, c.name));
            }
        }
        if let Some(image) = vm.package_state::<Image>() {
            for i in &image.items {
                out.push_str(&format!("[{}: {}] ", i.slot, i.name));
            }
        }
    }
    out.push_str("\n\n");
    let start = screen.lines.len().saturating_sub(VISIBLE_LINES);
    out.push_str(&screen.lines[start..].join("\n"));
    match &screen.waiting {
        Waiting::Choice(_, options) => {
            for (i, option) in options.iter().enumerate() {
                out.push_str(&format!("\n[{}] {}", i + 1, option));
            }
        }
        Waiting::Advance(_) => out.push_str("\n▼"),
        Waiting::Nothing => {}
    }
    if screen.ended {
        out.push_str("\n(終わり)");
    }
    if let Some(menu) = screen.menu {
        let title = match menu {
            SlotMenu::Save => "セーブするスロット",
            SlotMenu::Load => "ロードするスロット",
        };
        out.push_str(&format!("\n\n{title}（1〜{SLOTS}。Esc でやめる）"));
        for slot in 1..=SLOTS {
            out.push_str(&format!("\n{}", slot_line(slot)));
        }
    }
    out.push_str("\n\nSpace/Enter: 次へ  数字: 選ぶ  F2: 日本語/English  F5: セーブ  F9: ロード");
    // Setting it every frame would lay the text out again every frame
    if text.0 != out {
        text.0 = out;
    }
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(AssetPlugin {
            file_path: "../../examples/mini-game".into(),
            watch_for_changes_override: Some(true),
            ..default()
        }))
        .add_plugins(
            YomiPlugin::new(|reg| {
                reg.stop::<(String,), ()>("ui::say")?;
                reg.stop::<(Option<Identity>, String), ()>("ui::say_as")?;
                reg.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")?;
                reg.bind(Sugar::Plain, "ui::say")?;
                reg.bind(Sugar::Quote, "ui::say_as")?;
                reg.bind(Sugar::Choice, "ui::choose")?;
                Ok(())
            })
            .script("chara.yomi")
            .script("shop.script.yomi")
            .script("game.script.yomi")
            .script("ending.script.yomi")
            .script("quest.script.yomi")
            .script("main.yomi"),
        )
        .init_resource::<Screen>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (on_commands, on_keys, render, render_status)
                .chain()
                .after(YomiSet),
        )
        .run();
}
