//! The local time offset scripts see.

use boa_engine::context::HostHooks;
use chrono::{DateTime, Datelike};

const DAY: i64 = 86_400;

/// Seconds east of UTC at `t` (Unix seconds), for scripts' `Date`.
pub(crate) fn offset_seconds(t: i64) -> i32 {
    struct Defaults;
    impl HostHooks for Defaults {}
    let system = |t| Defaults.local_timezone_offset_seconds(t);
    if cfg!(windows) { by_local_year(t, system) } else { system(t) }
}

/// The Windows call behind the default hook takes the rules of the year `t` has in UTC. Around New Year the local year
/// is the other one, and where the two years' rules differ the offset comes out wrong: in 2026, British Columbia,
/// Alberta and Manitoba have a change of rules on 1 January, which made 1 January read as 31 December in British
/// Columbia. When the years differ, ask again a day into the local year.
fn by_local_year(t: i64, lookup: impl Fn(i64) -> i32) -> i32 {
    let offset = lookup(t);
    let year = |s: i64| DateTime::from_timestamp(s, 0).map(|d| d.year());
    match (year(t.saturating_add(i64::from(offset))), year(t)) {
        (Some(local), Some(utc)) if local < utc => lookup(t.saturating_sub(DAY)),
        (Some(local), Some(utc)) if local > utc => lookup(t.saturating_add(DAY)),
        _ => offset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-01-01T00:00:00Z.
    const NEW_YEAR_2026: i64 = 1_767_225_600;
    const HOUR: i64 = 3600;

    /// What Windows answers on British Columbia time: standard time (-8) through 2025, but by 2026's rules, which
    /// change over at local midnight, -7 for the first seven hours of 2026 in UTC.
    fn british_columbia(t: i64) -> i32 {
        if (NEW_YEAR_2026..NEW_YEAR_2026 + 7 * HOUR).contains(&t) { -7 * 3600 } else { -8 * 3600 }
    }

    #[test]
    fn the_offset_around_new_year_follows_the_local_years_rules() {
        for hour in -48..48 {
            let t = NEW_YEAR_2026 + hour * HOUR;
            assert_eq!(by_local_year(t, british_columbia), -8 * 3600, "{hour} h from New Year");
        }
    }

    /// East of UTC the local year runs ahead: its rules are asked for there too.
    #[test]
    fn a_local_year_ahead_of_utc_takes_its_own_rules() {
        let zone = |t: i64| if t < NEW_YEAR_2026 { 2 * 3600 } else { 3 * 3600 };
        assert_eq!(by_local_year(NEW_YEAR_2026 - HOUR, zone), 3 * 3600);
        assert_eq!(by_local_year(NEW_YEAR_2026 - 5 * HOUR, zone), 2 * 3600);
    }

    #[test]
    fn a_time_past_the_calendar_keeps_the_offset_given() {
        for t in [i64::MIN, i64::MAX] {
            assert_eq!(by_local_year(t, |_| 3600), 3600);
        }
    }
}
