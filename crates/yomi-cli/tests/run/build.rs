//! `yomi build` and running the compiled program with `yomi run`

use super::multi_module::{GAME, project};
use super::*;

// @spec: cli-run.compiled.start cli-build.registry
#[test]
fn compiled_program_runs_like_the_scripts() {
    let dir = project("build", GAME);
    // The entry file is not the first file in path order: `yomi build` puts its module first
    let entry = dir.join("main.script.yomi");
    let out = dir.join("game.yomic");
    let o = yomi(
        &[
            "--lang",
            "en",
            "build",
            entry.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.stdout, "");
    let from_sources = yomi(
        &["--lang", "en", "run", entry.to_str().unwrap()],
        "\n\n\n\n\n\n",
    );
    let compiled = yomi(
        &["--lang", "en", "run", out.to_str().unwrap()],
        "\n\n\n\n\n\n",
    );
    assert_eq!(compiled.code, 0, "{}", compiled.stderr);
    assert_eq!(compiled.stdout, from_sources.stdout);
    // A label of the first module can be named alone
    let o = yomi(
        &[
            "--lang",
            "en",
            "run",
            out.to_str().unwrap(),
            "--start",
            "back",
        ],
        "\n",
    );
    assert!(o.stdout.contains("戻った 5"), "{}", o.stdout);
}

// @spec: cli-run.compiled.options
#[test]
fn compiled_program_refuses_root_and_watch() {
    let dir = project("build-options", GAME);
    let out = dir.join("game.yomic");
    let entry = dir.join("main.script.yomi");
    let o = yomi(
        &[
            "build",
            entry.to_str().unwrap(),
            "--output",
            out.to_str().unwrap(),
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let o = yomi(
        &["--lang", "en", "run", out.to_str().unwrap(), "--watch"],
        "",
    );
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("--watch"), "{}", o.stderr);
}

// @spec: cli-run.compiled.magic
#[test]
fn damaged_compiled_program_is_an_error() {
    let dir = project("build-damaged", GAME);
    let out = dir.join("game.yomic");
    let entry = dir.join("main.script.yomi");
    let o = yomi(
        &[
            "build",
            entry.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let mut bytes = std::fs::read(&out).unwrap();
    let n = bytes.len();
    bytes[n - 10] ^= 0xff;
    std::fs::write(&out, bytes).unwrap();
    let o = yomi(&["--lang", "en", "run", out.to_str().unwrap()], "");
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains("damaged"), "{}", o.stderr);
}

#[test]
fn script_with_errors_is_not_written() {
    let dir = project(
        "build-errors",
        &[(
            "main.script.yomi",
            "label start {\n  let x: int = \"a\"\n}\n",
        )],
    );
    let out = dir.join("game.yomic");
    let entry = dir.join("main.script.yomi");
    let o = yomi(
        &[
            "build",
            entry.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
        ],
        "",
    );
    assert_eq!(o.code, 1);
    assert!(!out.exists());
}
