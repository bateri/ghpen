//! A moment as the list writes it: the month and the day, and the days of the calendar the queries
//! need (the program has no calendar crate: the days are counted from 1970).

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "Nov 9" of "2026-11-09T14:20:00Z"; what is not a date is left as it came.
#[must_use]
pub fn short_date(stamp: &str) -> String {
    let mut parts = stamp.get(..10).unwrap_or(stamp).split('-');
    let _year = parts.next();
    let month = parts
        .next()
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    let day = parts.next().and_then(|d| d.parse::<u32>().ok());
    match (month, day) {
        (Some(month), Some(day)) => format!("{month} {day}"),
        _ => stamp.to_owned(),
    }
}

/// The days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date of the days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The day, `2026-11-26`, of seconds since the epoch (UTC).
#[must_use]
pub fn day_of(epoch_seconds: u64) -> String {
    let days = i64::try_from(epoch_seconds / 86_400).unwrap_or(0);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The moment, `2026-11-26T10:00:00Z`, of seconds since the epoch (UTC), as GitHub writes one.
#[must_use]
pub fn moment_of(epoch_seconds: u64) -> String {
    let in_day = epoch_seconds % 86_400;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        day_of(epoch_seconds),
        in_day / 3600,
        in_day % 3600 / 60,
        in_day % 60
    )
}

/// The day `back` days before `day` (`2026-11-26`), or `day` where it is not a day.
#[must_use]
pub fn days_before(day: &str, back: i64) -> String {
    let mut parts = day.split('-').map(|part| part.parse::<i64>().ok());
    match (
        parts.next().flatten(),
        parts.next().flatten(),
        parts.next().flatten(),
    ) {
        (Some(year), Some(month), Some(date))
            if (1..=12).contains(&month) && (1..=31).contains(&date) =>
        {
            let (year, month, date) = civil_from_days(days_from_civil(year, month, date) - back);
            format!("{year:04}-{month:02}-{date:02}")
        }
        _ => day.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_the_month_and_the_day() {
        assert_eq!(short_date("2026-11-09T14:20:00Z"), "Nov 9");
        assert_eq!(short_date("2026-01-31T00:00:00Z"), "Jan 31");
        assert_eq!(short_date("soon"), "soon");
        assert_eq!(short_date("2026-13-01T00:00:00Z"), "2026-13-01T00:00:00Z");
    }

    #[test]
    fn the_calendar_counts_days_across_months_and_years() {
        assert_eq!(day_of(0), "1970-01-01");
        assert_eq!(day_of(1_795_000_000), "2026-11-18");
        assert_eq!(moment_of(1_795_000_000), "2026-11-18T11:06:40Z");
        assert_eq!(moment_of(0), "1970-01-01T00:00:00Z");
        assert_eq!(days_before("2026-11-26", 14), "2026-11-12");
        assert_eq!(days_before("2026-01-05", 14), "2025-12-22");
        assert_eq!(days_before("2024-03-01", 1), "2024-02-29");
        assert_eq!(days_before("later", 3), "later");
    }
}
