//! Tests of `time` through scripts.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};

fn shown(decls: &str, expr: &str) -> Result<String, VmErrorKind> {
    let src =
        format!("use std::time\n{decls}\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n");
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind)? {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => Ok(s.to_string()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn t(expr: &str) -> String {
    shown("", expr).unwrap()
}

fn code(expr: &str) -> String {
    match shown("", expr) {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-time.calendar pkg-time.out-of-range
#[test]
fn calendar_arithmetic() {
    assert_eq!(
        t("time::date(2026, 1, 31).add_months(1).format_date()"),
        "2026-02-28"
    );
    assert_eq!(
        t("time::date(2024, 2, 29).add_years(1).format_date()"),
        "2025-02-28"
    );
    assert_eq!(t("time::date(2026, 12, 9).weekday()"), "Weekday::Wednesday");
    assert_eq!(
        t("time::date(2026, 12, 9).next_weekday(time::Weekday::Wednesday).format_date()"),
        "2026-12-16"
    );
    assert_eq!(
        t("time::date(2026, 12, 9).days_between(time::date(2027, 1, 1))"),
        "23"
    );
    assert_eq!(
        t("time::date(2026, 12, 31).add_days(1).format_date()"),
        "2027-01-01"
    );
    assert_eq!(t("time::date(2024, 12, 31).day_of_year()"), "366");
    assert_eq!(t("time::days_in_month(2026, 2)"), "28");
    assert_eq!(t("time::is_valid_date(2026, 2, 29)"), "false");
    assert_eq!(t("time::from_number(7)"), "Some(Weekday::Sunday)");
    assert_eq!(code("time::date(2026, 2, 30)"), "time.invalid_date");
    assert_eq!(
        code("time::date(9999, 12, 31).add_days(1)"),
        "time.out_of_range"
    );
}

// @spec: pkg-time.operators
#[test]
fn datetimes_and_durations() {
    let decls = "fn next_billing(now: time::DateTime) -> time::DateTime {\n    let d = now.to_offset(540).date.add_months(1)\n    return time::datetime(d, 9, 0, 0, offset: 540)\n}\n";
    assert_eq!(
        shown(decls, "next_billing(time::from_unix(0)).format_datetime()").unwrap(),
        "1970-02-01T09:00:00+09:00"
    );
    assert_eq!(
        t("(time::from_unix(0) + time::hours(25)).format_datetime()"),
        "1970-01-02T01:00:00Z"
    );
    assert_eq!(
        t("(time::from_unix(100) - time::from_unix(0)).total_millis()"),
        "100000"
    );
    assert_eq!(
        t("(time::seconds(2) * 3 - time::millis(500)).as_secs_float()"),
        "5.5"
    );
    assert_eq!(t("(-time::from_secs_float(1.25)).nanos"), "-250000000");
    assert_eq!(t("time::from_unix(-1).unix()"), "-1");
    assert_eq!(
        t("time::from_unix(0, 540).same_instant(time::from_unix(0))"),
        "true"
    );
    assert_eq!(code("time::from_unix(0, 2000)"), "time.invalid_offset");
    assert_eq!(
        code("time::Duration { secs: 1, nanos: -1 }.total_seconds()"),
        "time.invalid_duration"
    );
}

// @spec: pkg-time.ord pkg-time.values
#[test]
fn values_order_and_parse() {
    assert_eq!(
        t("time::date(2026, 1, 2) < time::date(2026, 1, 10)"),
        "true"
    );
    assert_eq!(t("time::from_unix(0, 540) > time::from_unix(0)"), "true");
    assert_eq!(t("time::from_unix(1) > time::from_unix(0, 540)"), "true");
    assert_eq!(t("time::seconds(1) < time::millis(1001)"), "true");
    assert_eq!(
        t("[time::date(2026, 3, 1), time::date(2025, 1, 1)].sorted().map(|d| d.format_date())"),
        "[2025-01-01, 2026-03-01]"
    );
    assert_eq!(
        t("time::parse_datetime(\"2026-12-09T14:30:00.25+09:00\").map(|d| d.format_datetime())"),
        "Some(2026-12-09T14:30:00.25+09:00)"
    );
    assert_eq!(t("time::parse_date(\"2026-13-01\")"), "None");
}

#[test]
fn calendar_helpers_and_minutes() {
    assert_eq!(t("time::is_leap_year(2000)"), "true");
    assert_eq!(t("time::is_leap_year(2024)"), "true");
    assert_eq!(t("time::is_leap_year(1900)"), "false");
    assert_eq!(t("time::is_leap_year(2025)"), "false");
    assert_eq!(
        t("time::first_of_month(time::date(2024, 2, 17)).format_date()"),
        "2024-02-01"
    );
    assert_eq!(
        t("time::last_of_month(time::date(2024, 2, 17)).format_date()"),
        "2024-02-29"
    );
    assert_eq!(
        t("time::last_of_month(time::date(2025, 2, 17)).format_date()"),
        "2025-02-28"
    );
    assert_eq!(
        t("time::start_of_day(time::date(2026, 5, 3), 540).format_datetime()"),
        "2026-05-03T00:00:00+09:00"
    );
    assert_eq!(t("time::minutes(3).total_seconds()"), "180");
}

// @spec: pkg-time.no-leap-seconds
#[test]
fn a_leap_second_reads_as_second_59() {
    assert_eq!(
        t("time::parse_datetime(\"2026-12-31T23:59:60Z\").map(|d| d.format_datetime())"),
        "Some(2026-12-31T23:59:59Z)"
    );
}

// @spec: pkg-time.day-length pkg-time.duration-range
#[test]
fn a_day_is_86400_seconds_and_a_duration_stays_in_the_range_of_int() {
    assert_eq!(t("time::days(1).secs"), "86400");
    assert_eq!(t("time::days(1) == time::hours(24)"), "true");
    assert_eq!(
        t("time::seconds(9223372036854775807).secs"),
        "9223372036854775807"
    );
    assert_eq!(
        code("time::seconds(9223372036854775807) + time::seconds(1)"),
        "time.out_of_range"
    );
    assert_eq!(code("time::days(9223372036854775807)"), "time.out_of_range");
}

// @spec: pkg-time.compound-assign pkg-time.compound-assign-range
#[test]
fn compound_assignment_works_on_datetimes_and_durations() {
    let decls = "fn later() -> str {\n    let mut dt = time::from_unix(0)\n    dt += time::hours(2)\n    dt -= time::minutes(30)\n    let mut d = time::seconds(10)\n    d += time::seconds(5)\n    d -= time::seconds(3)\n    d *= 4\n    return \"${dt.format_datetime()} ${d.secs}\"\n}\nfn too_long() -> int {\n    let mut d = time::seconds(9223372036854775807)\n    d += time::seconds(1)\n    return d.secs\n}\n";
    assert_eq!(shown(decls, "later()").unwrap(), "1970-01-01T01:30:00Z 48");
    match shown(decls, "too_long()") {
        Err(VmErrorKind::CommandFailed { code, .. }) => assert_eq!(code, "time.out_of_range"),
        other => panic!("{other:?}"),
    }
}
