//! Unit tests of the registry: binding quote lines and choices to commands, and script types derived from Rust types.

use super::*;

fn full() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("say").unwrap();
    r.stop::<(Option<Identity>, String), ()>("say_as").unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("choose")
        .unwrap();
    r
}

#[test]
fn quote_and_choice_can_bind_to_commands_of_matching_shape() {
    let mut r = full();
    r.bind(Sugar::Plain, "say").unwrap();
    r.bind(Sugar::Quote, "say_as").unwrap();
    r.bind(Sugar::Choice, "choose").unwrap();
    assert!(r.quote_binding().is_some() && r.choice_binding().is_some());
}

#[test]
fn commands_of_wrong_shape_cannot_bind_and_double_binding_is_rejected() {
    let mut r = full();
    // Quote lines are (Option<Identity>, str); choices are (list<str>, list<Option<str>>) -> int
    assert!(matches!(
        r.bind(Sugar::Quote, "say"),
        Err(RegistryError::SugarMismatch(_))
    ));
    assert!(matches!(
        r.bind(Sugar::Choice, "say_as"),
        Err(RegistryError::SugarMismatch(_))
    ));
    assert!(matches!(
        r.bind(Sugar::Plain, "say_as"),
        Err(RegistryError::SugarMismatch(_))
    ));
    assert!(matches!(
        r.bind(Sugar::Choice, "nowhere"),
        Err(RegistryError::UnknownCommand(_))
    ));
    r.bind(Sugar::Choice, "choose").unwrap();
    assert!(matches!(
        r.bind(Sugar::Choice, "choose"),
        Err(RegistryError::AlreadyBound(Sugar::Choice))
    ));
}

#[test]
fn ignore_can_be_specified_once_per_sugar() {
    let mut r = full();
    r.ignore(Sugar::Quote).unwrap();
    r.ignore(Sugar::Choice).unwrap();
    assert!(matches!(
        r.ignore(Sugar::Quote),
        Err(RegistryError::AlreadyBound(Sugar::Quote))
    ));
    assert!(r.quote_binding().is_some());
}

#[test]
fn script_types_can_be_derived_from_rust_types() {
    assert_eq!(<Identity as YomiType>::ty(), Ty::Identity);
    assert_eq!(<Vec<String> as YomiType>::ty(), Ty::list(Ty::Str));
    assert_eq!(
        <Option<Vec<i64>> as YomiType>::ty(),
        Ty::option(Ty::list(Ty::Int))
    );
    assert_eq!(
        <Option<Identity> as YomiType>::ty().name(),
        "Option<Identity>"
    );
}

#[test]
fn map_keys_inside_function_types_are_checked() {
    let mut r = Registry::new();
    let bad = Ty::map(Ty::Float, Ty::Int);
    let in_fn = Ty::Fn(vec![bad.clone()].into(), Shared::new(Ty::Unit));
    assert!(matches!(
        r.check_ty("f", &in_fn),
        Err(RegistryError::InvalidMapKey(_))
    ));
    let in_ret = Ty::Fn(Vec::new().into(), Shared::new(bad));
    assert!(matches!(
        r.check_ty("f", &in_ret),
        Err(RegistryError::InvalidMapKey(_))
    ));
    let good = Ty::Fn(
        vec![Ty::map(Ty::Str, Ty::Float)].into(),
        Shared::new(Ty::Unit),
    );
    assert_eq!(r.check_ty("f", &good), Ok(()));
}

#[test]
fn setters_given_an_old_name_report_an_unknown_command() {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.alias("ui::talk", "ui::say").unwrap();
    assert_eq!(
        r.no_history("ui::talk"),
        Err(RegistryError::UnknownCommand("ui::talk".into()))
    );
    assert_eq!(
        r.charge_by_size("ui::talk"),
        Err(RegistryError::UnknownCommand("ui::talk".into()))
    );
    assert_eq!(
        r.charge_by_size("ui::say"),
        Err(RegistryError::InvalidParams("ui::say".into()))
    );
}
