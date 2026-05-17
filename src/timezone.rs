use crate::clock::{Date, DateTime, Time};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(target_arch = "arm", derive(defmt::Format))]
pub enum LocalTimePolicy {
    FixedOffset { minutes: i16 },
    EuropeBerlin,
}

pub fn local_from_utc(utc: DateTime, policy: LocalTimePolicy) -> Option<DateTime> {
    let offset = match policy {
        LocalTimePolicy::FixedOffset { minutes } => minutes,
        LocalTimePolicy::EuropeBerlin => berlin_offset_minutes(utc)?,
    };

    utc.to_fixed_offset(offset)
}

pub fn utc_from_local(local: DateTime, policy: LocalTimePolicy) -> Option<DateTime> {
    match policy {
        LocalTimePolicy::FixedOffset { minutes } => DateTime::from_fixed_offset(local, minutes),
        LocalTimePolicy::EuropeBerlin => utc_from_berlin_local(local),
    }
}

pub fn next_alarm_utc_for_policy(
    utc_now: DateTime,
    alarm_hour: u8,
    alarm_minute: u8,
    policy: LocalTimePolicy,
) -> Option<DateTime> {
    let alarm_time = Time::new(alarm_hour, alarm_minute, 0)?;
    let local_now = local_from_utc(utc_now, policy)?;

    let alarm_date = if local_now.time < alarm_time {
        local_now.date
    } else {
        local_now.date.add_days(1)?
    };

    utc_from_local(
        DateTime {
            date: alarm_date,
            time: alarm_time,
        },
        policy,
    )
}

fn utc_from_berlin_local(local: DateTime) -> Option<DateTime> {
    let summer_candidate = DateTime::from_fixed_offset(local, 120)?;
    if local_from_utc(summer_candidate, LocalTimePolicy::EuropeBerlin) == Some(local) {
        return Some(summer_candidate);
    }

    let winter_candidate = DateTime::from_fixed_offset(local, 60)?;
    if local_from_utc(winter_candidate, LocalTimePolicy::EuropeBerlin) == Some(local) {
        return Some(winter_candidate);
    }

    None
}

fn berlin_offset_minutes(utc: DateTime) -> Option<i16> {
    let start = DateTime {
        date: last_sunday(utc.date.year, 3)?,
        time: Time::new(1, 0, 0)?,
    };
    let end = DateTime {
        date: last_sunday(utc.date.year, 10)?,
        time: Time::new(1, 0, 0)?,
    };

    if utc >= start && utc < end {
        Some(120)
    } else {
        Some(60)
    }
}

fn last_sunday(year: u16, month: u8) -> Option<Date> {
    let mut day = 31;
    while Date::new(year, month, day).is_none() {
        day -= 1;
    }

    loop {
        let date = Date::new(year, month, day)?;
        if day_of_week(date)? == 0 {
            return Some(date);
        }
        day -= 1;
    }
}

fn day_of_week(date: Date) -> Option<u8> {
    let mut month = i32::from(date.month);
    let mut year = i32::from(date.year);
    if month < 3 {
        month += 12;
        year -= 1;
    }

    let q = i32::from(date.day);
    let k = year % 100;
    let j = year / 100;
    let h = (q + ((13 * (month + 1)) / 5) + k + (k / 4) + (j / 4) + (5 * j)).rem_euclid(7);
    Some(((h + 6) % 7) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> DateTime {
        DateTime::new(year, month, day, hour, minute, second).unwrap()
    }

    #[test]
    fn finds_last_sunday_in_march_2026() {
        assert_eq!(last_sunday(2026, 3), Some(Date::new(2026, 3, 29).unwrap()));
    }

    #[test]
    fn finds_last_sunday_in_october_2026() {
        assert_eq!(
            last_sunday(2026, 10),
            Some(Date::new(2026, 10, 25).unwrap())
        );
    }

    #[test]
    fn berlin_offset_is_standard_before_march_transition() {
        assert_eq!(berlin_offset_minutes(dt(2026, 3, 29, 0, 59, 59)), Some(60));
    }

    #[test]
    fn berlin_offset_is_dst_at_march_transition() {
        assert_eq!(berlin_offset_minutes(dt(2026, 3, 29, 1, 0, 0)), Some(120));
    }

    #[test]
    fn berlin_offset_is_dst_before_october_transition() {
        assert_eq!(
            berlin_offset_minutes(dt(2026, 10, 25, 0, 59, 59)),
            Some(120)
        );
    }

    #[test]
    fn berlin_offset_is_standard_at_october_transition() {
        assert_eq!(berlin_offset_minutes(dt(2026, 10, 25, 1, 0, 0)), Some(60));
    }

    #[test]
    fn converts_summer_berlin_local_alarm_to_utc() {
        assert_eq!(
            utc_from_local(dt(2026, 7, 1, 6, 0, 0), LocalTimePolicy::EuropeBerlin),
            Some(dt(2026, 7, 1, 4, 0, 0))
        );
    }

    #[test]
    fn converts_winter_berlin_local_alarm_to_utc() {
        assert_eq!(
            utc_from_local(dt(2026, 1, 1, 6, 0, 0), LocalTimePolicy::EuropeBerlin),
            Some(dt(2026, 1, 1, 5, 0, 0))
        );
    }

    #[test]
    fn next_berlin_alarm_before_summer_alarm_is_same_local_day() {
        assert_eq!(
            next_alarm_utc_for_policy(
                dt(2026, 7, 1, 3, 59, 0),
                6,
                0,
                LocalTimePolicy::EuropeBerlin,
            ),
            Some(dt(2026, 7, 1, 4, 0, 0))
        );
    }

    #[test]
    fn next_berlin_alarm_after_summer_alarm_is_next_local_day() {
        assert_eq!(
            next_alarm_utc_for_policy(dt(2026, 7, 1, 4, 0, 0), 6, 0, LocalTimePolicy::EuropeBerlin,),
            Some(dt(2026, 7, 2, 4, 0, 0))
        );
    }
}
