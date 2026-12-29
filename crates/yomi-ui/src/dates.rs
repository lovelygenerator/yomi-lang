//! The arithmetic of the calendar.

use yomi_std::time::Date;

/// The number of days of the month of the date.
pub(crate) fn days_in_month(d: &Date) -> i64 {
    (28..=31)
        .rev()
        .find(|day| Date::new(d.year, d.month, *day).is_some())
        .unwrap_or(28)
}

/// The day of the week of the first day of the month (0: Sunday).
pub(crate) fn first_weekday(d: &Date) -> i64 {
    // The days since a Sunday, counted with January and February at the end of the year before (Sakamoto)
    const SHIFT: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if d.month < 3 { d.year - 1 } else { d.year };
    let shift = SHIFT[(d.month - 1).rem_euclid(12) as usize];
    (y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + shift + 1).rem_euclid(7)
}

/// The first day of the month `by` months later, or `None` past the years that a date can have.
pub(crate) fn turned(d: &Date, by: i64) -> Option<Date> {
    let months = d.year * 12 + d.month - 1 + by;
    Date::new(months.div_euclid(12), months.rem_euclid(12) + 1, 1)
}

/// `2026-04-01`.
pub(crate) fn text(d: &Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i64, month: i64, day: i64) -> Date {
        Date { year, month, day }
    }

    #[test]
    fn months_have_their_days_and_weekdays() {
        assert_eq!(days_in_month(&date(2024, 2, 1)), 29);
        assert_eq!(days_in_month(&date(2026, 2, 1)), 28);
        assert_eq!(days_in_month(&date(2026, 4, 9)), 30);
        assert_eq!(first_weekday(&date(2026, 4, 1)), 3);
        assert_eq!(first_weekday(&date(2024, 2, 10)), 4);
        assert_eq!(first_weekday(&date(2000, 1, 1)), 6);
        assert_eq!(turned(&date(2026, 1, 31), -1), Some(date(2025, 12, 1)));
        assert_eq!(turned(&date(2026, 12, 31), 1), Some(date(2027, 1, 1)));
        assert_eq!(turned(&date(9999, 12, 1), 1), None);
    }
}
