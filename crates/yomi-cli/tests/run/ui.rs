//! yomi run with the package `ui` (`ui::show`)

use super::*;

const SETTINGS: &str = r#"use ui

label start {
    let mut volume = 60.0
    let mut voice = true
    loop {
        let screen = ui::column() {
            text("Settings")
            slider("volume", volume, max: 100)
            check("voice", voice)
            row() {
                button("reset") { text("Back to"); text("60") }
                button("apply", "Apply").enabled(false)
            }
        }
        match @ui::show(screen) {
            ui::Event::Pressed(_) => { volume = 60.0 }
            ui::Event::Changed(id, value) => {
                if id == "volume" { volume = value } else { voice = value == 1.0 }
            }
            ui::Event::Dismissed => { break }
            _ => {}
        }
    }
    @ui::say("${volume} ${voice}")
}
"#;

fn script(test: &str) -> (std::path::PathBuf, String) {
    let dir = scratch(test);
    let p = write_file(&dir, "a.yomi", SETTINGS);
    let p = p.to_str().unwrap().to_string();
    (dir, p)
}

#[test]
fn a_screen_lists_its_parts_and_takes_ids_and_values() {
    let (_, p) = script("ui_show");
    let o = yomi(
        &["--lang", "en", "run", &p, "--auto"],
        "volume 40\nvoice\n\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let screen =
        "  Settings\n  [volume] 60 (0 - 100)\n  [voice] 1\n  [reset] Back to 60\n  [-] Apply\n";
    assert!(o.stdout.contains(screen), "{}", o.stdout);
    assert!(o.stdout.contains("40.0 false\n"), "{}", o.stdout);
}

#[test]
fn the_branches_of_a_screen_are_explored_and_kept_as_answers() {
    let (dir, p) = script("ui_test");
    std::fs::create_dir_all(dir.join("tests/golden")).unwrap();
    let made = yomi(&["--lang", "en", "test", &p, "--update"], "");
    assert_eq!(made.code, 0, "{}{}", made.stdout, made.stderr);
    let goldens = std::fs::read_dir(dir.join("tests/golden")).unwrap();
    let texts: Vec<String> = goldens
        .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert!(texts.iter().any(|t| t.contains("answer volume 100\n")));
    let again = yomi(&["--lang", "en", "test", &p], "");
    assert_eq!(again.code, 0, "{}{}", again.stdout, again.stderr);
}

#[test]
fn answers_that_no_part_gives_and_the_end_of_input_are_errors() {
    let (_, p) = script("ui_bad");
    for answer in ["apply\n", "volume\n", "reset 1\n", "voice 2\n", ""] {
        let o = yomi(&["--lang", "en", "run", &p, "--auto"], answer);
        assert_eq!(o.code, 1, "{answer:?}");
        assert!(!o.stderr.is_empty(), "{answer:?}");
    }
    // By hand, it asks again
    let o = yomi(&["--lang", "en", "run", &p], "apply\n\n\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stderr.contains("volume, voice, reset"), "{}", o.stderr);
}

#[test]
fn a_dialog_and_a_picker_are_listed_and_answered() {
    let src = r#"use ui

label start {
    let mut quality = 1
    let mut asking = false
    loop {
        let screen = ui::column() {
            if asking {
                dialog { button("yes", "Yes") }
            }
            picker("quality", ["Low", "Middle", "High"], quality)
            button("tab", "Screen").selected(true)
            button("close", "Close")
        }
        match @ui::show(screen) {
            ui::Event::Pressed(id) => {
                if id == "yes" { break }
                asking = true
            }
            ui::Event::Changed(_, value) => { quality = to_int(value) }
            ui::Event::Dismissed => { asking = false }
            _ => {}
        }
    }
    @ui::say("${quality}")
}
"#;
    let dir = scratch("ui_dialog");
    let p = write_file(&dir, "a.yomi", src);
    let p = p.to_str().unwrap();
    let run = |answers: &str| yomi(&["--lang", "en", "run", p, "--auto"], answers);
    let o = run("quality 2\nclose\nyes\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    let first = "  [quality] 0: Low 1*: Middle 2: High\n  [tab] * Screen\n  [close] Close\n";
    assert!(o.stdout.contains(first), "{}", o.stdout);
    let asking = "  [yes] Yes\n  [-] 0: Low 1: Middle 2*: High\n  [-] * Screen\n  [-] Close\n";
    assert!(o.stdout.contains(asking), "{}", o.stdout);
    assert!(o.stdout.contains("\n2\n"), "{}", o.stdout);
    for bad in ["quality 3\n", "quality 0.5\n", "close\nclose\n"] {
        assert_eq!(run(bad).code, 1, "{bad:?}");
    }
}

#[test]
fn texts_dates_colors_and_points_are_answered() {
    let src = r##"use std::color
use std::time
use ui

label start {
    let mut name = ""
    let mut memo = "a"
    let mut day = time::date(2026, 12, 24)
    let mut ink = color::rgb(1, 0, 0)
    let mut spot = 0.0
    loop {
        let screen = ui::column() {
            text_input("name", name, placeholder: "Name")
            text_area("name of the place", memo)
            tabs("tab", ["Low", "High"], 0)
            date_picker("day", day)
            color_picker("ink", ink)
            canvas("map", [])
            check("voice", true, "Voice")
        }
        match @ui::show(screen) {
            ui::Event::Edited(id, s) => {
                if id == "name" { name = s } else { memo = s }
            }
            ui::Event::Dated(_, d) => { day = d }
            ui::Event::Colored(_, c) => { ink = c }
            ui::Event::Touched(_, touch, at) => {
                if touch == ui::Touch::Move { spot = at.x }
            }
            ui::Event::Pressed(_) => { break }
            _ => {}
        }
    }
    @ui::say("<${name}> <${memo}> ${day.month} ${ink.b} ${spot}")
}
"##;
    let dir = scratch("ui_form");
    let p = write_file(&dir, "a.yomi", src);
    let p = p.to_str().unwrap();
    let run = |answers: &str| yomi(&["--lang", "en", "run", p, "--auto"], answers);
    let answers = "name Mori no  ban\nname of the place b\\nc\nday 2027-01-31\nink #0000ff\nmap 1 2\nmap move 3 4\nname\n";
    let o = run(answers);
    assert_eq!(o.code, 0, "{}", o.stderr);
    let first = "  [name] \"\"\n  [name of the place] \"a\"\n  [tab] 0*: Low 1: High\n  [day] 2026-12-24\n  [ink] #ff0000ff\n  [map] (x y)\n  [voice] 1 Voice\n";
    assert!(o.stdout.contains(first), "{}", o.stdout);
    let end = "<Mori no  ban> <b\nc> 1 1.0 3.0\n";
    assert!(o.stdout.contains(end), "{}", o.stdout);
    // An id and a space write an empty text
    let o = run("name a\nname \nname\n");
    assert!(o.stdout.contains("<> <a>"), "{}", o.stdout);
    for bad in ["day 2026-02-30\n", "ink red\n", "map 1\n", "tab\n", "day\n"] {
        assert_eq!(run(bad).code, 1, "{bad:?}");
    }
}

const WALK: &str = r#"use ui
use sketch::frame
use sketch::play

save var steps: int = 0

label walk() -> bool {
    loop {
        let t = @ui::frame(ui::column() {
            canvas("room", keys: ["ArrowUp"]).size(80, 80)
            button("quit", "Quit")
        })
        for e in t.events {
            match e {
                ui::Event::Key(_, _) => { steps = (steps + 1).min(2) }
                ui::Event::Pressed(_) => { return true }
                ui::Event::Dismissed => { return false }
                _ => {}
            }
        }
    }
}

label start {
    let quit = call walk()
    @ui::say("${steps} ${quit}")
}

#[test]
label a_key_is_a_step {
    let game = spawn walk()
    @play::frame(frame::Input { keys_pressed: ["ArrowUp"], .. })
    assert_eq(steps, 1)
    @ui::answer(ui::Event::Pressed("quit"))
    let result = game.join()
    assert_eq(result, Ok(true))
}
"#;

#[test]
fn a_screen_of_every_frame_takes_a_line_for_each_frame() {
    let dir = scratch("ui_frame");
    let p = write_file(&dir, "a.yomi", WALK);
    let p = p.to_str().unwrap();
    let run = |answers: &str| yomi(&["--lang", "en", "run", p, "--auto"], answers);
    let o = run("\nroom ArrowUp\nquit\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    let screen = "  [room] (x y) ArrowUp\n  [quit] Quit\n";
    assert_eq!(o.stdout.matches(screen).count(), 3, "{}", o.stdout);
    assert!(o.stdout.contains("1 true\n"), "{}", o.stdout);
    let o = run("Escape\n");
    assert!(o.stdout.contains("0 false\n"), "{}", o.stdout);
    // The end of the input ends the run, as at frame::next
    assert_eq!(run("\n").code, 0);
    assert_eq!(run("room ArrowDown\n").code, 1);
}

#[test]
fn a_screen_of_every_frame_is_tested_and_explored() {
    let dir = scratch("ui_frame_test");
    let p = write_file(&dir, "a.yomi", WALK);
    let p = p.to_str().unwrap();
    std::fs::create_dir_all(dir.join("tests/golden")).unwrap();
    let made = yomi(&["--lang", "en", "test", p, "--update"], "");
    assert_eq!(made.code, 0, "{}{}", made.stdout, made.stderr);
    assert!(made.stdout.contains("a_key_is_a_step ... ok (2 frames)"));
    let goldens = std::fs::read_dir(dir.join("tests/golden")).unwrap();
    let texts: Vec<String> = goldens
        .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert!(texts.iter().any(|t| t.contains("answer room ArrowUp\n")));
    assert!(texts.iter().any(|t| t.contains("answer Escape\n")));
    let again = yomi(&["--lang", "en", "test", p], "");
    assert_eq!(again.code, 0, "{}{}", again.stdout, again.stderr);
}
