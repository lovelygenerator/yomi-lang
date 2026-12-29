//! Registering the packages in bulk: `register_all`, `register_compute` and `register_stops`.

use yomi_core::{CommandKind, Registry, RegistryError, Sugar};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

#[test]
fn register_all_registers_every_package_regardless_of_dependencies() {
    let reg = registry();
    let mut names: Vec<String> = reg.packages().map(|p| p.name).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "color", "event", "flow", "geom", "grid", "hash", "heap", "input", "json", "log",
            "math", "metrics", "noise", "rand", "regex", "spatial", "text", "time", "tween"
        ]
    );
    assert_eq!(reg.command_kind("text::len"), Some(CommandKind::Query));
    assert_eq!(reg.command_kind("input::text"), Some(CommandKind::Stop));
    assert_eq!(reg.command_kind("input::integer"), Some(CommandKind::Stop));
    assert_eq!(reg.command_kind("input::confirm"), Some(CommandKind::Stop));
}

#[test]
fn register_all_rejects_second_call_and_keeps_registry() {
    let mut reg = registry();
    let before = reg.packages().count();
    assert!(matches!(
        yomi_std::register_all(&mut reg),
        Err(RegistryError::DuplicatePackage(_))
    ));
    assert_eq!(reg.packages().count(), before);
}

fn stop_names(reg: &Registry) -> Vec<String> {
    let mut v: Vec<String> = reg
        .commands()
        .into_iter()
        .filter(|c| c.kind == CommandKind::Stop)
        .map(|c| c.name)
        .collect();
    v.sort();
    v
}

// @spec: std-io.register-fns std-io.no-stop-commands
#[test]
fn register_compute_has_no_stop_commands_and_register_stops_has_exactly_stop_commands() {
    let mut compute = Registry::new();
    yomi_std::register_compute(&mut compute).unwrap();
    assert!(stop_names(&compute).is_empty());
    assert_eq!(compute.packages().count(), 16);

    let mut stops = Registry::new();
    yomi_std::register_stops(&mut stops).unwrap();
    let mut names: Vec<String> = stops.packages().map(|p| p.name).collect();
    names.sort();
    assert_eq!(names, ["event", "flow", "input"]);
    let mut expected: Vec<String> = yomi_std::STOP_COMMANDS
        .iter()
        .map(|s| s.to_string())
        .collect();
    expected.sort();
    assert_eq!(stop_names(&stops), expected);

    let mut both = Registry::new();
    yomi_std::register_compute(&mut both).unwrap();
    yomi_std::register_stops(&mut both).unwrap();
    let mut all = Registry::new();
    yomi_std::register_all(&mut all).unwrap();
    let names = |r: &Registry| {
        let mut v: Vec<String> = r.packages().map(|p| p.name).collect();
        v.sort();
        v
    };
    assert_eq!(names(&both), names(&all));
    assert_eq!(stop_names(&all), expected);
}

#[test]
fn register_compute_leaves_the_registry_unchanged_on_failure() {
    let mut reg = Registry::new();
    reg.package::<yomi_std::time::TimePkg>().unwrap();
    assert!(yomi_std::register_compute(&mut reg).is_err());
    assert_eq!(reg.packages().count(), 1);
}
