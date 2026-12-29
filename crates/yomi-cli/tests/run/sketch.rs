//! yomi run, check and test with the sketch packages (`sketch::gfx`, `sketch::frame`)

use super::*;

const SKETCH: &str = "use sketch::gfx\nuse std::color\nuse sketch::frame\n\nfn draw(x: float) -> list<gfx::Shape> {\n  return [gfx::clear(color::gray(0)), gfx::circle(x, 20, 5, gfx::fill(color::gray(1)))]\n}\n\nlabel start {\n  @frame::size(320, 240)\n  let mut x = 0.0\n  while x < 2 {\n    let { dt } = @frame::next(draw(x))\n    x += 60 * dt\n  }\n  終わり ${x}\n  end\n}\n";

fn script(test: &str) -> String {
    let dir = scratch(test);
    write_file(&dir, "a.script.yomi", SKETCH)
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn frames_advance_by_a_60th_of_a_second_on_enter() {
    let p = script("sketch_frames");
    let o = yomi(&["--lang", "ja", "run", &p], "\n\n\n\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(
        o.stdout,
        "（スケッチのキャンバス 320 × 240: Enter で進みます）\n（スケッチのフレーム、図形 2 個: Enter で 1/60 秒後の次のフレームへ）\n（スケッチのフレーム、図形 2 個: Enter で 1/60 秒後の次のフレームへ）\n終わり 2.0\n（おわり）\n"
    );
}

#[test]
fn the_end_of_input_at_a_frame_ends_the_run() {
    let p = script("sketch_eof");
    let o = yomi(&["--lang", "en", "run", &p], "\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout
            .ends_with("press Enter for the next frame, 1/60 s later)\n"),
        "{}",
        o.stdout
    );
}

#[test]
fn check_and_test_know_the_sketch_packages() {
    let p = script("sketch_check");
    let o = yomi(&["--lang", "en", "check", &p], "");
    assert_eq!(o.code, 0, "{}", o.stderr);
    let o = yomi(&["--lang", "en", "test", &p, "--json"], "");
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    let report: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(report["paths"].as_array().unwrap().len(), 1, "{}", o.stdout);
    assert_eq!(report["truncated"], false);
    assert_eq!(report["unanswered"].as_array().unwrap().len(), 0);
}

#[test]
fn golden_files_replay_sketches_with_auto() {
    let p = script("sketch_golden");
    let dir = Path::new(&p).parent().unwrap();
    std::fs::create_dir_all(dir.join("tests/golden")).unwrap();
    let o = yomi(&["--lang", "en", "test", &p, "--update"], "");
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    let o = yomi(&["--lang", "en", "test", &p], "");
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(!o.stdout.contains("mismatch"), "{}", o.stdout);
    let o = yomi(&["--lang", "en", "run", &p, "--auto"], "");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.ends_with("終わり 2.0\n(end)\n"), "{}", o.stdout);
}
