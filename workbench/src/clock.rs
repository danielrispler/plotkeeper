//! The one wall clock: now, in Unix milliseconds. A caller that keeps seconds divides at its edge.

use std::time::UNIX_EPOCH;

/// Now, in Unix milliseconds; 0 on a clock set before 1970.
pub fn now_ms() -> u64 {
    UNIX_EPOCH
        .elapsed()
        .map_or(0, |since| since.as_millis() as u64)
}

const DAY_MS: u64 = 86_400_000;

/// The UTC date of `ms`, in Unix milliseconds, as `YYYY-MM-DD` (Howard Hinnant's
/// `civil_from_days`).
pub fn utc_date(ms: u64) -> String {
    let days = ms / DAY_MS + 719_468;
    let (era, day_of_era) = (days / 146_097, days % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    format!("{year}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::utc_date;

    #[test]
    fn the_utc_date_of_a_millisecond() {
        let cases: [(u64, &str); 5] = [
            (0, "1970-01-01"),
            (86_399_999, "1970-01-01"),
            (86_400_000, "1970-01-02"),
            (951_782_400_000, "2000-02-29"),
            (1_796_169_599_999, "2026-12-01"),
        ];
        for (ms, want) in cases {
            assert_eq!(utc_date(ms), want, "{ms}");
        }
    }
}
