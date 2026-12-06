//! Today's date in UTC. The budget is per day, and the day should be the same
//! everywhere, no matter which time zone the computer is in.
//!
//! Deliberately without a library of its own: only the date is needed.

use std::time::{SystemTime, UNIX_EPOCH};

/// Date for seconds since 1 January 1970, as "2026-11-19". Pure.
pub fn utc_date(seconds_since_epoch: u64) -> String {
    // Convert days since 1970 into year, month, day. The method counts in eras
    // of 400 years, in which the calendar repeats exactly, and lets the year
    // begin in March so that the leap day comes at the end.
    let days = seconds_since_epoch / 86_400 + 719_468; // days since 1 March 0000
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153; // 0 = March
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Today's date according to the computer's clock.
pub fn today() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    utc_date(seconds)
}
