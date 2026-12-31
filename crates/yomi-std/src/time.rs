//! The `time` package: dates, date-times with a fixed offset from UTC, lengths of time and their ISO 8601 (RFC 3339) text
//! (query commands only; `spec/packages/time.md`).
//!
//! The calendar is the proleptic Gregorian one (years −9999 to 9999) computed with `jiff`, without time zone data, so the
//! results are the same everywhere.

use crate::prelude::*;

use jiff::civil;
use serde::{Deserialize, Serialize};
use yomi_core::{BinaryOp, CommandError, Ctx, IntoValue, Package, PackageReg, UnaryOp, YomiType};

/// A date (`time::Date`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "time")]
pub struct Date {
    /// The year (−9999 to 9999).
    pub year: i64,
    /// The month (1 to 12).
    pub month: i64,
    /// The day (1 to the number of days of the month).
    pub day: i64,
}

/// A date and time with its offset from UTC (`time::DateTime`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "time")]
pub struct DateTime {
    /// The date.
    pub date: Date,
    /// The hour (0 to 23).
    pub hour: i64,
    /// The minute (0 to 59).
    pub minute: i64,
    /// The second (0 to 59).
    pub second: i64,
    /// The nanosecond (0 to 999999999).
    pub nanos: i64,
    /// The offset from UTC, in minutes (−1080 to 1080).
    pub offset: i64,
}

/// A length of time (`time::Duration`): `secs + nanos / 10⁹` seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "time")]
pub struct Duration {
    /// Whole seconds.
    pub secs: i64,
    /// The fraction in nanoseconds (−999999999 to 999999999, with the sign of `secs` when both are not 0).
    pub nanos: i64,
}

/// A day of the week (`time::Weekday`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "time")]
pub enum Weekday {
    /// Monday (1).
    Monday,
    /// Tuesday (2).
    Tuesday,
    /// Wednesday (3).
    Wednesday,
    /// Thursday (4).
    Thursday,
    /// Friday (5).
    Friday,
    /// Saturday (6).
    Saturday,
    /// Sunday (7).
    Sunday,
}

const WEEKDAYS: [Weekday; 7] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
    Weekday::Sunday,
];

const NANOS_PER_SEC: i128 = 1_000_000_000;
const NANOS_PER_DAY: i128 = 86_400 * NANOS_PER_SEC;
const MAX_OFFSET: i64 = 1080;

impl Weekday {
    /// The ISO 8601 number (Monday is 1, Sunday is 7).
    pub fn number(self) -> i64 {
        WEEKDAYS
            .iter()
            .position(|w| *w == self)
            .map_or(1, |i| i as i64 + 1)
    }

    /// The day of the number `n` (1 to 7).
    pub fn from_number(n: i64) -> Option<Weekday> {
        n.checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| WEEKDAYS.get(i).copied())
    }
}

fn out_of_range(command: &str) -> CommandError {
    CommandError::with_code("time.out_of_range", [("command", command.into())])
}

fn invalid_date(command: &str, year: i64, month: i64, day: i64) -> CommandError {
    CommandError::with_code(
        "time.invalid_date",
        [
            ("command", command.into()),
            ("year", year.into()),
            ("month", month.into()),
            ("day", day.into()),
        ],
    )
}

fn civil_of(year: i64, month: i64, day: i64) -> Option<civil::Date> {
    civil::Date::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    )
    .ok()
}

impl Date {
    /// The date, if it exists.
    pub fn new(year: i64, month: i64, day: i64) -> Option<Date> {
        civil_of(year, month, day).map(Date::from_civil)
    }

    fn from_civil(d: civil::Date) -> Date {
        Date {
            year: d.year().into(),
            month: d.month().into(),
            day: d.day().into(),
        }
    }

    fn civil(self, command: &str) -> Result<civil::Date, CommandError> {
        civil_of(self.year, self.month, self.day)
            .ok_or_else(|| invalid_date(command, self.year, self.month, self.day))
    }

    /// Days since 1970-01-01 (negative before).
    fn days(c: civil::Date) -> i64 {
        c.duration_since(civil::date(1970, 1, 1)).as_secs() / 86_400
    }

    fn from_days(command: &str, days: i64) -> Result<Date, CommandError> {
        let secs = days
            .checked_mul(86_400)
            .ok_or_else(|| out_of_range(command))?;
        civil::date(1970, 1, 1)
            .checked_add(jiff::SignedDuration::from_secs(secs))
            .map(Date::from_civil)
            .map_err(|_| out_of_range(command))
    }
}

impl DateTime {
    fn check(self, command: &str) -> Result<civil::Date, CommandError> {
        let d = self.date.civil(command)?;
        if !(0..24).contains(&self.hour)
            || !(0..60).contains(&self.minute)
            || !(0..60).contains(&self.second)
            || !(0..1_000_000_000).contains(&self.nanos)
        {
            return Err(CommandError::with_code(
                "time.invalid_time",
                [
                    ("command", command.into()),
                    ("hour", self.hour.into()),
                    ("minute", self.minute.into()),
                    ("second", self.second.into()),
                    ("nanos", self.nanos.into()),
                ],
            ));
        }
        check_offset(command, self.offset)?;
        Ok(d)
    }

    /// Nanoseconds since 1970-01-01T00:00:00Z.
    fn instant(self, command: &str) -> Result<i128, CommandError> {
        let d = self.check(command)?;
        let local = i128::from(Date::days(d)) * NANOS_PER_DAY
            + i128::from(self.hour * 3600 + self.minute * 60 + self.second) * NANOS_PER_SEC
            + i128::from(self.nanos);
        Ok(local - i128::from(self.offset) * 60 * NANOS_PER_SEC)
    }

    fn from_instant(command: &str, utc: i128, offset: i64) -> Result<DateTime, CommandError> {
        check_offset(command, offset)?;
        let local = utc + i128::from(offset) * 60 * NANOS_PER_SEC;
        let days =
            i64::try_from(local.div_euclid(NANOS_PER_DAY)).map_err(|_| out_of_range(command))?;
        let rest = local.rem_euclid(NANOS_PER_DAY);
        let secs = (rest / NANOS_PER_SEC) as i64;
        Ok(DateTime {
            date: Date::from_days(command, days)?,
            hour: secs / 3600,
            minute: secs / 60 % 60,
            second: secs % 60,
            nanos: (rest % NANOS_PER_SEC) as i64,
            offset,
        })
    }
}

fn check_offset(command: &str, offset: i64) -> Result<(), CommandError> {
    if (-MAX_OFFSET..=MAX_OFFSET).contains(&offset) {
        Ok(())
    } else {
        Err(CommandError::with_code(
            "time.invalid_offset",
            [("command", command.into()), ("offset", offset.into())],
        ))
    }
}

impl Duration {
    /// The length of `n` nanoseconds, if `secs` fits in an `i64`.
    pub fn from_nanos(n: i128) -> Option<Duration> {
        Some(Duration {
            secs: i64::try_from(n / NANOS_PER_SEC).ok()?,
            nanos: (n % NANOS_PER_SEC) as i64,
        })
    }

    /// The length in nanoseconds, if the fields are in range.
    pub fn to_nanos(self) -> Option<i128> {
        let ok = (-999_999_999..=999_999_999).contains(&self.nanos)
            && !(self.secs > 0 && self.nanos < 0)
            && !(self.secs < 0 && self.nanos > 0);
        ok.then(|| i128::from(self.secs) * NANOS_PER_SEC + i128::from(self.nanos))
    }

    fn nanos_of(self, command: &str) -> Result<i128, CommandError> {
        self.to_nanos().ok_or_else(|| {
            CommandError::with_code(
                "time.invalid_duration",
                [
                    ("command", command.into()),
                    ("secs", self.secs.into()),
                    ("nanos", self.nanos.into()),
                ],
            )
        })
    }
}

fn duration(command: &str, n: i128) -> Result<Duration, CommandError> {
    Duration::from_nanos(n).ok_or_else(|| out_of_range(command))
}

fn scaled(command: &str, n: i64, unit: i128) -> Result<Duration, CommandError> {
    i128::from(n)
        .checked_mul(unit)
        .ok_or_else(|| out_of_range(command))
        .and_then(|x| duration(command, x))
}

fn sign_of(o: core::cmp::Ordering) -> i64 {
    o as i64
}

/// `YYYY-MM-DD`, or a sign and six digits for the year outside 0 to 9999.
fn format_date(d: Date) -> String {
    if (0..=9999).contains(&d.year) {
        format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
    } else {
        let sign = if d.year < 0 { '-' } else { '+' };
        format!("{sign}{:06}-{:02}-{:02}", d.year.abs(), d.month, d.day)
    }
}

fn format_datetime(dt: DateTime) -> String {
    let mut s = format!(
        "{}T{:02}:{:02}:{:02}",
        format_date(dt.date),
        dt.hour,
        dt.minute,
        dt.second
    );
    if dt.nanos != 0 {
        let frac = format!("{:09}", dt.nanos);
        s.push('.');
        s.push_str(frac.trim_end_matches('0'));
    }
    if dt.offset == 0 {
        s.push('Z');
    } else {
        let sign = if dt.offset < 0 { '-' } else { '+' };
        let m = dt.offset.abs();
        s.push_str(&format!("{sign}{:02}:{:02}", m / 60, m % 60));
    }
    s
}

/// Reads `n` ASCII digits at the start of `s`.
fn digits(s: &str, n: usize) -> Option<(i64, &str)> {
    let head = s.get(..n)?;
    if !head.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((head.parse().ok()?, &s[n..]))
}

/// Reads a date at the start of `s` (the forms of [`format_date`]).
fn read_date(s: &str) -> Option<(Date, &str)> {
    let (year, rest) = match s.as_bytes().first()? {
        b'+' | b'-' => {
            let (y, rest) = digits(&s[1..], 6)?;
            (if s.starts_with('-') { -y } else { y }, rest)
        }
        _ => digits(s, 4)?,
    };
    let rest = rest.strip_prefix('-')?;
    let (month, rest) = digits(rest, 2)?;
    let rest = rest.strip_prefix('-')?;
    let (day, rest) = digits(rest, 2)?;
    Some((Date::new(year, month, day)?, rest))
}

fn parse_date(s: &str) -> Option<Date> {
    match read_date(s)? {
        (d, "") => Some(d),
        _ => None,
    }
}

fn parse_datetime(s: &str) -> Option<DateTime> {
    let (date, rest) = read_date(s)?;
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let (hour, rest) = digits(rest, 2)?;
    let (minute, rest) = digits(rest.strip_prefix(':')?, 2)?;
    let (second, mut rest) = digits(rest.strip_prefix(':')?, 2)?;
    let mut nanos = 0;
    if let Some(frac) = rest.strip_prefix('.') {
        let n = frac.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&n) {
            return None;
        }
        nanos = frac[..n].parse::<i64>().ok()? * 10i64.pow(9 - n as u32);
        rest = &frac[n..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let (h, r) = digits(&rest[1..], 2)?;
            let (m, r) = digits(r.strip_prefix(':')?, 2)?;
            if !r.is_empty() || m > 59 {
                return None;
            }
            sign * (h * 60 + m)
        }
    };
    // A leap second is read as the second before it
    let second = if second == 60 { 59 } else { second };
    let dt = DateTime {
        date,
        hour,
        minute,
        second,
        nanos,
        offset,
    };
    dt.check("time::parse_datetime").ok().map(|_| dt)
}

fn from_secs_float(command: &str, x: f64) -> Result<Duration, CommandError> {
    let whole = x.trunc();
    if whole.abs() >= 9.223_372_036_854_776e18 {
        return Err(out_of_range(command));
    }
    let mut secs = whole as i64;
    let mut nanos = ((x - whole) * 1e9).round() as i64;
    if nanos.abs() == 1_000_000_000 {
        secs = secs
            .checked_add(nanos.signum())
            .ok_or_else(|| out_of_range(command))?;
        nanos = 0;
    }
    Ok(Duration { secs, nanos })
}

/// The `time` package (`spec/packages/time.md`).
pub struct TimePkg;

fn register_dates(reg: &mut PackageReg<'_, TimePkg>) {
    reg.query(
        "time::date",
        |_: &Ctx<TimePkg>, year: i64, month: i64, day: i64| {
            Date::new(year, month, day).ok_or_else(|| invalid_date("time::date", year, month, day))
        },
    )
    .param_names(&["year", "month", "day"]);
    reg.query(
        "time::is_valid_date",
        |_: &Ctx<TimePkg>, year: i64, month: i64, day: i64| Date::new(year, month, day).is_some(),
    )
    .param_names(&["year", "month", "day"]);
    reg.query("time::weekday", |_: &Ctx<TimePkg>, d: Date| {
        let c = d.civil("time::weekday")?;
        Ok::<_, CommandError>(WEEKDAYS[c.weekday().to_monday_zero_offset() as usize])
    })
    .param_names(&["d"]);
    reg.query("time::day_of_year", |_: &Ctx<TimePkg>, d: Date| {
        Ok::<_, CommandError>(i64::from(d.civil("time::day_of_year")?.day_of_year()))
    })
    .param_names(&["d"]);
    reg.query(
        "time::days_in_month",
        |_: &Ctx<TimePkg>, year: i64, month: i64| {
            civil_of(year, month, 1)
                .map(|c| i64::from(c.days_in_month()))
                .ok_or_else(|| invalid_date("time::days_in_month", year, month, 1))
        },
    )
    .param_names(&["year", "month"]);
    reg.query("time::is_leap_year", |_: &Ctx<TimePkg>, year: i64| {
        civil_of(year, 1, 1)
            .map(|c| c.in_leap_year())
            .ok_or_else(|| invalid_date("time::is_leap_year", year, 1, 1))
    })
    .param_names(&["year"]);
    reg.query("time::add_days", |_: &Ctx<TimePkg>, d: Date, n: i64| {
        let days = Date::days(d.civil("time::add_days")?);
        let to = days
            .checked_add(n)
            .ok_or_else(|| out_of_range("time::add_days"))?;
        Date::from_days("time::add_days", to)
    })
    .param_names(&["d", "n"]);
    reg.query("time::add_months", |_: &Ctx<TimePkg>, d: Date, n: i64| {
        add_span("time::add_months", d, |s| s.try_months(n))
    })
    .param_names(&["d", "n"]);
    reg.query("time::add_years", |_: &Ctx<TimePkg>, d: Date, n: i64| {
        add_span("time::add_years", d, |s| s.try_years(n))
    })
    .param_names(&["d", "n"]);
    reg.query(
        "time::days_between",
        |_: &Ctx<TimePkg>, a: Date, b: Date| {
            Ok::<_, CommandError>(
                Date::days(b.civil("time::days_between")?)
                    - Date::days(a.civil("time::days_between")?),
            )
        },
    )
    .param_names(&["a", "b"]);
    reg.query("time::first_of_month", |_: &Ctx<TimePkg>, d: Date| {
        Ok::<_, CommandError>(Date::from_civil(
            d.civil("time::first_of_month")?.first_of_month(),
        ))
    })
    .param_names(&["d"]);
    reg.query("time::last_of_month", |_: &Ctx<TimePkg>, d: Date| {
        Ok::<_, CommandError>(Date::from_civil(
            d.civil("time::last_of_month")?.last_of_month(),
        ))
    })
    .param_names(&["d"]);
    reg.query("time::number", |_: &Ctx<TimePkg>, w: Weekday| w.number())
        .param_names(&["w"]);
    reg.query("time::from_number", |_: &Ctx<TimePkg>, n: i64| {
        Weekday::from_number(n)
    })
    .param_names(&["n"]);
    reg.query(
        "time::next_weekday",
        |_: &Ctx<TimePkg>, d: Date, w: Weekday| {
            let days = Date::days(d.civil("time::next_weekday")?);
            let now = (days + 3).rem_euclid(7) + 1;
            let ahead = (w.number() - now - 1).rem_euclid(7) + 1;
            Date::from_days("time::next_weekday", days + ahead)
        },
    )
    .param_names(&["d", "w"]);
}

fn add_span(
    command: &str,
    d: Date,
    span: impl FnOnce(jiff::Span) -> Result<jiff::Span, jiff::Error>,
) -> Result<Date, CommandError> {
    let c = d.civil(command)?;
    let s = span(jiff::Span::new()).map_err(|_| out_of_range(command))?;
    c.checked_add(s)
        .map(Date::from_civil)
        .map_err(|_| out_of_range(command))
}

fn register_datetimes(reg: &mut PackageReg<'_, TimePkg>) {
    reg.query(
        "time::datetime",
        |_: &Ctx<TimePkg>, date: Date, hour: i64, minute: i64, second: i64, offset: i64| {
            let dt = DateTime {
                date,
                hour,
                minute,
                second,
                nanos: 0,
                offset,
            };
            dt.check("time::datetime").map(|_| dt)
        },
    )
    .param_names(&["date", "hour", "minute", "second", "offset"])
    .defaults(&[("offset", 0i64.into_value())]);
    reg.query(
        "time::start_of_day",
        |_: &Ctx<TimePkg>, date: Date, offset: i64| {
            let dt = DateTime {
                date,
                hour: 0,
                minute: 0,
                second: 0,
                nanos: 0,
                offset,
            };
            dt.check("time::start_of_day").map(|_| dt)
        },
    )
    .param_names(&["date", "offset"])
    .defaults(&[("offset", 0i64.into_value())]);
    reg.query(
        "time::from_unix",
        |_: &Ctx<TimePkg>, secs: i64, offset: i64| {
            DateTime::from_instant("time::from_unix", i128::from(secs) * NANOS_PER_SEC, offset)
        },
    )
    .param_names(&["secs", "offset"])
    .defaults(&[("offset", 0i64.into_value())]);
    reg.query("time::unix", |_: &Ctx<TimePkg>, dt: DateTime| {
        let n = dt.instant("time::unix")?;
        Ok::<_, CommandError>(n.div_euclid(NANOS_PER_SEC) as i64)
    })
    .param_names(&["dt"]);
    reg.query(
        "time::to_offset",
        |_: &Ctx<TimePkg>, dt: DateTime, offset: i64| {
            let n = dt.instant("time::to_offset")?;
            DateTime::from_instant("time::to_offset", n, offset)
        },
    )
    .param_names(&["dt", "offset"]);
    reg.query(
        "time::same_instant",
        |_: &Ctx<TimePkg>, a: DateTime, b: DateTime| {
            Ok::<_, CommandError>(
                a.instant("time::same_instant")? == b.instant("time::same_instant")?,
            )
        },
    )
    .param_names(&["a", "b"]);
}

fn register_durations(reg: &mut PackageReg<'_, TimePkg>) {
    for (name, unit) in [
        ("time::millis", 1_000_000i128),
        ("time::seconds", NANOS_PER_SEC),
        ("time::minutes", 60 * NANOS_PER_SEC),
        ("time::hours", 3600 * NANOS_PER_SEC),
        ("time::days", NANOS_PER_DAY),
    ] {
        reg.query(name, move |_: &Ctx<TimePkg>, n: i64| scaled(name, n, unit))
            .param_names(&["n"]);
    }
    reg.query("time::from_secs_float", |_: &Ctx<TimePkg>, x: f64| {
        from_secs_float("time::from_secs_float", x)
    })
    .param_names(&["x"]);
    reg.query("time::total_seconds", |_: &Ctx<TimePkg>, d: Duration| {
        d.nanos_of("time::total_seconds").map(|_| d.secs)
    })
    .param_names(&["d"]);
    reg.query("time::total_millis", |_: &Ctx<TimePkg>, d: Duration| {
        let n = d.nanos_of("time::total_millis")? / 1_000_000;
        i64::try_from(n).map_err(|_| out_of_range("time::total_millis"))
    })
    .param_names(&["d"]);
    reg.query("time::as_secs_float", |_: &Ctx<TimePkg>, d: Duration| {
        d.nanos_of("time::as_secs_float")?;
        Ok::<_, CommandError>(d.secs as f64 + d.nanos as f64 / 1e9)
    })
    .param_names(&["d"]);
}

fn register_text(reg: &mut PackageReg<'_, TimePkg>) {
    reg.query("time::parse_date", |_: &Ctx<TimePkg>, s: String| {
        parse_date(&s)
    })
    .param_names(&["s"]);
    reg.query("time::parse_datetime", |_: &Ctx<TimePkg>, s: String| {
        parse_datetime(&s)
    })
    .param_names(&["s"]);
    reg.query("time::format_date", |_: &Ctx<TimePkg>, d: Date| {
        d.civil("time::format_date").map(|_| format_date(d))
    })
    .param_names(&["d"]);
    reg.query("time::format_datetime", |_: &Ctx<TimePkg>, dt: DateTime| {
        dt.check("time::format_datetime")
            .map(|_| format_datetime(dt))
    })
    .param_names(&["dt"]);
}

fn register_operators(reg: &mut PackageReg<'_, TimePkg>) {
    reg.binary_op(
        BinaryOp::Add,
        |_: &Ctx<TimePkg>, dt: DateTime, d: Duration| {
            let n = dt.instant("time::add")? + d.nanos_of("time::add")?;
            DateTime::from_instant("time::add", n, dt.offset)
        },
    );
    reg.binary_op(
        BinaryOp::Sub,
        |_: &Ctx<TimePkg>, dt: DateTime, d: Duration| {
            let n = dt.instant("time::sub")? - d.nanos_of("time::sub")?;
            DateTime::from_instant("time::sub", n, dt.offset)
        },
    );
    reg.binary_op(
        BinaryOp::Sub,
        |_: &Ctx<TimePkg>, a: DateTime, b: DateTime| {
            duration(
                "time::sub",
                a.instant("time::sub")? - b.instant("time::sub")?,
            )
        },
    );
    reg.binary_op(
        BinaryOp::Add,
        |_: &Ctx<TimePkg>, a: Duration, b: Duration| {
            duration(
                "time::add",
                a.nanos_of("time::add")? + b.nanos_of("time::add")?,
            )
        },
    );
    reg.binary_op(
        BinaryOp::Sub,
        |_: &Ctx<TimePkg>, a: Duration, b: Duration| {
            duration(
                "time::sub",
                a.nanos_of("time::sub")? - b.nanos_of("time::sub")?,
            )
        },
    );
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<TimePkg>, d: Duration, n: i64| {
        let x = d.nanos_of("time::mul")?;
        x.checked_mul(i128::from(n))
            .ok_or_else(|| out_of_range("time::mul"))
            .and_then(|x| duration("time::mul", x))
    });
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<TimePkg>, n: i64, d: Duration| {
        let x = d.nanos_of("time::mul")?;
        x.checked_mul(i128::from(n))
            .ok_or_else(|| out_of_range("time::mul"))
            .and_then(|x| duration("time::mul", x))
    });
    reg.unary_op(UnaryOp::Neg, |_: &Ctx<TimePkg>, d: Duration| {
        duration("time::neg", -d.nanos_of("time::neg")?)
    });
}

fn register_order(reg: &mut PackageReg<'_, TimePkg>) {
    reg.query("time::cmp_dates", |_: &Ctx<TimePkg>, a: Date, b: Date| {
        sign_of((a.year, a.month, a.day).cmp(&(b.year, b.month, b.day)))
    })
    .internal();
    reg.query(
        "time::cmp_datetimes",
        |_: &Ctx<TimePkg>, a: DateTime, b: DateTime| {
            let x = (a.instant("time::cmp")?, a.offset);
            let y = (b.instant("time::cmp")?, b.offset);
            Ok::<_, CommandError>(sign_of(x.cmp(&y)))
        },
    )
    .internal();
    reg.query(
        "time::cmp_durations",
        |_: &Ctx<TimePkg>, a: Duration, b: Duration| {
            Ok::<_, CommandError>(sign_of(
                a.nanos_of("time::cmp")?.cmp(&b.nanos_of("time::cmp")?),
            ))
        },
    )
    .internal();
}

impl Package for TimePkg {
    const NAME: &'static str = "time";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Date>();
        reg.ty::<DateTime>();
        reg.ty::<Duration>();
        reg.ty::<Weekday>();
        register_dates(reg);
        register_datetimes(reg);
        register_durations(reg);
        register_text(reg);
        register_operators(reg);
        register_order(reg);
        reg.source(include_str!("time.yomi"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trips() {
        let dt = parse_datetime("2026-12-09T14:30:00.250+09:00").unwrap();
        assert_eq!(format_datetime(dt), "2026-12-09T14:30:00.25+09:00");
        assert_eq!(parse_datetime("2026-12-09 05:30:60z").unwrap().second, 59);
        assert!(parse_datetime("2026-12-09T05:30:00").is_none());
        assert!(parse_datetime("2026-02-30T05:30:00Z").is_none());
        assert_eq!(format_date(Date::new(-1, 3, 1).unwrap()), "-000001-03-01");
        assert_eq!(parse_date("-000001-03-01"), Date::new(-1, 3, 1));
        assert!(parse_date("2026-1-09").is_none());
    }

    #[test]
    fn instants_and_offsets() {
        let dt = DateTime::from_instant("t", 0, 540).unwrap();
        assert_eq!((dt.date.day, dt.hour, dt.offset), (1, 9, 540));
        let before = DateTime::from_instant("t", -1, 0).unwrap();
        assert_eq!(
            (before.date.year, before.second, before.nanos),
            (1969, 59, 999_999_999)
        );
        assert_eq!(before.instant("t").unwrap(), -1);
    }

    #[test]
    fn durations_keep_one_sign() {
        let d = Duration::from_nanos(-1_500_000_000).unwrap();
        assert_eq!((d.secs, d.nanos), (-1, -500_000_000));
        assert!(Duration { secs: 1, nanos: -1 }.to_nanos().is_none());
        let least = Duration {
            secs: -1,
            nanos: i64::MIN,
        };
        assert!(least.to_nanos().is_none());
        assert!(Weekday::from_number(i64::MIN).is_none());
        let f = from_secs_float("t", -0.9999999999).unwrap();
        assert_eq!((f.secs, f.nanos), (-1, 0));
    }
}
