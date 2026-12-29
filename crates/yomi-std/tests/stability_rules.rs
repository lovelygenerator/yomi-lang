//! The stable shape of the public Rust types of the standard packages seen from another crate
//! (`spec/host/21-stability.md`, 21.5): which are made with field names, and which enums are closed.

use yomi_core::{Package, Registry};
use yomi_std::log::{LogRecord, Severity};
use yomi_std::time::{Date, DateTime, Duration, Weekday};
use yomi_std::{color, geom, grid, spatial};

fn is_package<P: Package>(_: &P) {}

// @spec: stability-std.package-types
#[test]
fn package_types_and_registration_functions_are_public() {
    is_package(&geom::Geom);
    is_package(&yomi_std::flow::Flow);
    let mut all = Registry::new();
    yomi_std::register_all(&mut all).unwrap();
    let mut split = Registry::new();
    yomi_std::register_compute(&mut split).unwrap();
    yomi_std::register_stops(&mut split).unwrap();
    for name in yomi_std::STOP_COMMANDS {
        assert!(all.command_id(name).is_some(), "{name}");
        assert!(split.command_id(name).is_some(), "{name}");
    }
    assert!(!yomi_std::error_codes().is_empty());
}

// @spec: stability-std.geom-types
#[test]
fn geom_types_are_made_with_field_names() {
    let v = geom::Vec2 { x: 1.0, y: 2.0 };
    let r = geom::Rect {
        x: v.x,
        y: v.y,
        w: 3.0,
        h: 4.0,
    };
    let m = geom::Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: r.w,
        ty: r.h,
    };
    assert_eq!((m.tx, m.ty), (3.0, 4.0));
    let fv = geom::FxVec2::default();
    let fr = geom::FxRect {
        x: fv.x,
        y: fv.y,
        w: fv.x,
        h: fv.y,
    };
    let fm = geom::FxAffine {
        a: fr.x,
        b: fr.x,
        c: fr.x,
        d: fr.x,
        tx: fr.w,
        ty: fr.h,
    };
    assert_eq!(fm.tx, fv.x);
    // `Angle` is the exception: its field is private
    assert_eq!(geom::Angle::from_steps(3).steps(), 3);
}

// @spec: stability-std.color-types
#[test]
fn color_types_are_made_with_field_names() {
    let c = color::Color {
        r: 1.0,
        g: 0.5,
        b: 0.0,
        a: 1.0,
    };
    let row = color::Row {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
        k: 0.0,
    };
    let m = color::Matrix {
        r: row,
        g: row,
        b: row,
        a: row,
    };
    assert_eq!(m.g.g, 0.5);
}

// @spec: stability-std.grid-types
#[test]
fn grid_and_spatial_types_are_made_with_field_names() {
    let p = grid::Point { x: 2, y: 3 };
    let pair = spatial::Pair { a: p.x, b: p.y };
    assert_eq!((pair.a, pair.b), (2, 3));
}

// @spec: stability-std.time-types
#[test]
fn time_types_are_made_with_field_names() {
    let date = Date {
        year: 2026,
        month: 4,
        day: 1,
    };
    let at = DateTime {
        date,
        hour: 9,
        minute: 30,
        second: 0,
        nanos: 0,
        offset: 0,
    };
    let d = Duration { secs: 90, nanos: 0 };
    assert_eq!((at.date.month, at.minute, d.secs), (4, 30, 90));
}

// @spec: stability-std.closed-enums
#[test]
fn weekday_and_severity_are_matched_without_a_catch_all_arm() {
    // These compile in another crate only while the enums are not `#[non_exhaustive]`
    let day = |d: Weekday| match d {
        Weekday::Monday => 1,
        Weekday::Tuesday => 2,
        Weekday::Wednesday => 3,
        Weekday::Thursday => 4,
        Weekday::Friday => 5,
        Weekday::Saturday => 6,
        Weekday::Sunday => 7,
    };
    let level = |s: Severity| match s {
        Severity::Trace => 1,
        Severity::Debug => 2,
        Severity::Info => 3,
        Severity::Warn => 4,
        Severity::Error => 5,
        Severity::Fatal => 6,
    };
    assert_eq!((day(Weekday::Sunday), level(Severity::Fatal)), (7, 6));
}

// @spec: stability-std.other-types
#[test]
fn other_public_structs_are_made_by_associated_functions_and_read_by_fields() {
    let rec = LogRecord::new(Severity::Warn, "残り 3");
    assert_eq!(rec.severity, Severity::Warn);
    assert_eq!(rec.body, "残り 3");
    assert!(rec.attrs.is_empty());
}
