//! Modules from their text, and the files of a dialect.

use super::*;

const SHELF: &str = "pub fn price(n: int) -> int { n * 10 }\n";

fn plugin() -> YomiPlugin {
    YomiPlugin::new(|reg| reg.stop::<(String,), ()>("ui::say").map(|_| ())).immediate(["ui::say"])
}

fn app_of(plugin: YomiPlugin, files: &[(&str, &str)]) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .insert_resource(Time::<Virtual>::default())
        .init_resource::<Seen>()
        .add_plugins(plugin)
        .add_systems(Update, collect.after(YomiSet));
    set_files(&mut app, files);
    app
}

fn set_files(app: &mut App, files: &[(&str, &str)]) {
    let program = &mut app.world_mut().resource_mut::<YomiProject>().programs[0];
    program.modules = files
        .iter()
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect();
    program.dirty = true;
}

fn texts(app: &App) -> Vec<String> {
    seen(app).commands.iter().map(text_of).collect()
}

// @spec: bevy-plugin.module.shared
#[test]
fn a_module_is_in_every_program() {
    let main =
        "use shelf::prices\nlabel start {\n    @ui::say(\"${prices::price(4)}\")\n    end\n}\n";
    let mut app = app_of(
        plugin().script("main.yomi").module("shelf::prices", SHELF),
        &[("main", main)],
    );
    app.world_mut()
        .spawn(YomiRunner::new().start("main::start").seed(1));
    frame(&mut app, 0.0);
    assert_eq!(texts(&app), ["40"]);

    send(
        &mut app,
        YomiAddProgram {
            name: "later".to_string(),
            paths: vec!["main.yomi".to_string()],
        },
    );
    frame(&mut app, 0.0);
    let program = &mut app.world_mut().resource_mut::<YomiProject>().programs[1];
    program.modules = vec![("main".to_string(), main.replace('4', "5"))];
    program.dirty = true;
    app.world_mut().spawn(
        YomiRunner::new()
            .program("later")
            .start("main::start")
            .seed(1),
    );
    frame(&mut app, 0.0);
    assert_eq!(texts(&app), ["40", "50"]);
}

// @spec: bevy-plugin.module.duplicate
#[test]
#[should_panic(expected = "the module `shelf` is added twice")]
fn a_module_is_added_once() {
    let _ = plugin().module("shelf", SHELF).module("shelf", SHELF);
}

// @spec: bevy-plugin.module.duplicate
#[test]
fn a_module_with_the_name_of_a_file_is_a_diagnostic() {
    let mut app = app_of(
        plugin().script("main.yomi").module("main", SHELF),
        &[("main", "label start { end }\n")],
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).diagnostics, 1);
}

#[cfg(not(feature = "unstable-dialect"))]
#[test]
fn a_dialect_file_is_an_unknown_dsl_without_the_feature() {
    let mut app = app_of(
        plugin().script("prices.list.yomi"),
        &[("prices", "tea 3\n")],
    );
    frame(&mut app, 0.0);
    assert_eq!(seen(&app).diagnostics, 1);
}

#[cfg(feature = "unstable-dialect")]
mod files {
    use super::*;

    /// `tea 3` is `pub const tea = 3`.
    const CONVERTER: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    for l in dialect::lines(input.src) {
        let words = l.body.split(" ")
        if words.len() == 2 {
            b.line(l.number, "pub const ${words[0]}: int = ${words[1]}")
        } else {
            b.problem(l.number, l.col, "write `name price`")
        }
    }
    b.finish()
}
"#;

    const MAIN: &str = "use std::flow\nuse prices\nfn tea() -> int { prices::tea }\nlabel start {\n    @ui::say(\"${tea()}\")\n    @flow::wait(1.0)\n    @ui::say(\"${tea()}\")\n    end\n}\n";

    fn run(app: &mut App) {
        app.world_mut()
            .spawn(YomiRunner::new().start("main::start").seed(1));
        frame(app, 0.0);
    }

    // @spec: bevy-assets.dialect-files bevy-reload.dialect-files bevy-plugin.module.name
    #[test]
    fn a_dialect_file_is_converted_and_reloaded() {
        let mut app = app_of(
            plugin()
                .script("main.yomi")
                .script("data/prices.list.yomi")
                .module("lists::converter", CONVERTER)
                .dialect("list", "lists::converter"),
            &[("main", MAIN), ("prices", "tea 3\n")],
        );
        run(&mut app);
        assert_eq!(seen(&app).diagnostics, 0);
        // A mistake keeps the program before it
        set_files(&mut app, &[("main", MAIN), ("prices", "tea\n")]);
        frame(&mut app, 0.0);
        assert_eq!(seen(&app).diagnostics, 1);
        assert!(seen(&app).reloaded.is_empty());
        set_files(&mut app, &[("main", MAIN), ("prices", "tea 4\n")]);
        frame(&mut app, 0.0);
        assert_eq!(seen(&app).reloaded, [Ok(())]);
        frame(&mut app, 1.0);
        assert_eq!(texts(&app), ["3", "4"]);
    }

    // @spec: bevy-plugin.dialect.module
    #[test]
    fn the_converter_can_be_a_file_of_the_program() {
        let mut app = app_of(
            plugin()
                .script("main.yomi")
                .script("prices.list.yomi")
                .script("list.yomi")
                .dialect("list", "list"),
            &[("main", MAIN), ("prices", "tea 3\n"), ("list", CONVERTER)],
        );
        run(&mut app);
        let twice = CONVERTER.replace("= ${words[1]}", "= 2 * ${words[1]}");
        set_files(
            &mut app,
            &[("main", MAIN), ("prices", "tea 3\n"), ("list", &twice)],
        );
        frame(&mut app, 0.0);
        frame(&mut app, 1.0);
        assert_eq!(texts(&app), ["3", "6"]);
    }

    // @spec: bevy-plugin.dialect.duplicate bevy-plugin.dialect.package
    #[test]
    fn the_later_converter_of_a_name_is_used_and_the_package_comes_before_the_host() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        let plugin = YomiPlugin::new(|reg| {
            if reg.packages().any(|p| p.name == "dialect") {
                REGISTERED.store(true, Ordering::Relaxed);
            }
            reg.stop::<(String,), ()>("ui::say").map(|_| ())
        })
        .immediate(["ui::say"]);
        let mut app = app_of(
            plugin
                .script("main.yomi")
                .script("prices.list.yomi")
                .module("lists::converter", CONVERTER)
                .dialect("list", "lists::missing")
                .dialect("list", "lists::converter"),
            &[("main", MAIN), ("prices", "tea 3\n")],
        );
        run(&mut app);
        assert_eq!(seen(&app).diagnostics, 0);
        assert_eq!(texts(&app), ["3"]);
        assert!(REGISTERED.load(Ordering::Relaxed));
    }

    #[test]
    fn a_dialect_without_a_converter_is_a_diagnostic() {
        let mut app = app_of(
            plugin().script("prices.list.yomi"),
            &[("prices", "tea 3\n")],
        );
        frame(&mut app, 0.0);
        assert_eq!(seen(&app).diagnostics, 1);
    }
}
