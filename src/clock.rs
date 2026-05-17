use crate::timezone::{LocalTimePolicy, local_from_utc};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        if year == 0 {
            return None;
        }

        if month == 0 || month > 12 {
            return None;
        }

        if day == 0 || day > days_in_month(year, month) {
            return None;
        }

        Some(Self { year, month, day })
    }

    pub(crate) fn add_days(self, days: i32) -> Option<Self> {
        let mut date = self;

        if days >= 0 {
            for _ in 0..days {
                date = date.next_day()?;
            }
        } else {
            for _ in days..0 {
                date = date.previous_day()?;
            }
        }

        Some(date)
    }

    fn next_day(self) -> Option<Self> {
        let days_this_month = days_in_month(self.year, self.month);

        if self.day < days_this_month {
            return Some(Self {
                day: self.day + 1,
                ..self
            });
        }

        if self.month < 12 {
            return Some(Self {
                month: self.month + 1,
                day: 1,
                ..self
            });
        }

        Some(Self {
            year: self.year.checked_add(1)?,
            month: 1,
            day: 1,
        })
    }

    fn previous_day(self) -> Option<Self> {
        if self.day > 1 {
            return Some(Self {
                day: self.day - 1,
                ..self
            });
        }

        if self.month > 1 {
            let previous_month = self.month - 1;

            return Some(Self {
                month: previous_month,
                day: days_in_month(self.year, previous_month),
                ..self
            });
        }

        let previous_year = self.year.checked_sub(1)?;
        if previous_year == 0 {
            return None;
        }

        Some(Self {
            year: previous_year,
            month: 12,
            day: days_in_month(previous_year, 12),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Time {
    pub fn new(hour: u8, minute: u8, second: u8) -> Option<Self> {
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }

        Some(Self {
            hour,
            minute,
            second,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct DateTime {
    pub date: Date,
    pub time: Time,
}

impl DateTime {
    pub fn new(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<Self> {
        Some(Self {
            date: Date::new(year, month, day)?,
            time: Time::new(hour, minute, second)?,
        })
    }

    pub fn to_fixed_offset(self, offset_minutes: i16) -> Option<Self> {
        let total_minutes = i32::from(self.time.hour) * 60
            + i32::from(self.time.minute)
            + i32::from(offset_minutes);
        let day_offset = total_minutes.div_euclid(24 * 60);
        let local_minute_of_day = total_minutes.rem_euclid(24 * 60);

        Some(Self {
            date: self.date.add_days(day_offset)?,
            time: Time {
                hour: (local_minute_of_day / 60) as u8,
                minute: (local_minute_of_day % 60) as u8,
                second: self.time.second,
            },
        })
    }

    pub fn from_fixed_offset(local: Self, offset_minutes: i16) -> Option<Self> {
        local.to_fixed_offset(offset_minutes.checked_neg()?)
    }
}

pub fn next_alarm_utc(
    utc_now: DateTime,
    alarm_hour: u8,
    alarm_minute: u8,
    utc_offset_minutes: i16,
) -> Option<DateTime> {
    let alarm_time = Time::new(alarm_hour, alarm_minute, 0)?;
    let local_now = utc_now.to_fixed_offset(utc_offset_minutes)?;

    let alarm_date = if local_now.time < alarm_time {
        local_now.date
    } else {
        local_now.date.add_days(1)?
    };

    let local_alarm = DateTime {
        date: alarm_date,
        time: alarm_time,
    };

    DateTime::from_fixed_offset(local_alarm, utc_offset_minutes)
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlarmDecision {
    Idle,
    Fire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DailyAlarm {
    alarm_time: Time,
    local_time_policy: LocalTimePolicy,
    last_fired_local_day: Option<Date>,
}

impl DailyAlarm {
    pub fn new(hour: u8, minute: u8, local_time_policy: LocalTimePolicy) -> Option<Self> {
        Self::new_with_last_fired(hour, minute, local_time_policy, None)
    }

    pub fn new_with_last_fired(
        hour: u8,
        minute: u8,
        local_time_policy: LocalTimePolicy,
        last_fired_local_day: Option<Date>,
    ) -> Option<Self> {
        Some(Self {
            alarm_time: Time::new(hour, minute, 0)?,
            local_time_policy,
            last_fired_local_day,
        })
    }

    pub fn check(&mut self, utc_now: DateTime) -> Option<AlarmDecision> {
        let local_now = local_from_utc(utc_now, self.local_time_policy)?;

        if local_now.time < self.alarm_time {
            return Some(AlarmDecision::Idle);
        }

        if self.last_fired_local_day == Some(local_now.date) {
            return Some(AlarmDecision::Idle);
        }

        self.last_fired_local_day = Some(local_now.date);
        Some(AlarmDecision::Fire)
    }
}

pub trait Clock {
    fn now_utc(&self) -> Option<DateTime>;
    fn set_utc(&mut self, utc: DateTime);
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
struct FakeClock {
    now: Option<DateTime>,
}

#[cfg(test)]
impl FakeClock {
    fn new() -> Self {
        Self { now: None }
    }
}

#[cfg(test)]
impl Clock for FakeClock {
    fn now_utc(&self) -> Option<DateTime> {
        self.now
    }

    fn set_utc(&mut self, utc: DateTime) {
        self.now = Some(utc);
    }
}

#[cfg(test)]
mod tests {
    use crate::timezone::LocalTimePolicy;

    use super::*;

    #[test]
    fn fake_clock_returns_no_time_before_initialization() {
        let clock = FakeClock::new();

        assert_eq!(clock.now_utc(), None);
    }

    #[test]
    fn fake_clock_can_be_set_and_read_back() {
        let mut clock = FakeClock::new();
        let utc = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();

        clock.set_utc(utc);

        assert_eq!(clock.now_utc(), Some(utc));
    }

    #[test]
    fn converts_utc_to_fixed_offset_without_date_change() {
        let utc = DateTime::new(2026, 5, 10, 4, 30, 0).unwrap();

        let local = utc.to_fixed_offset(60).unwrap();

        assert_eq!(local, DateTime::new(2026, 5, 10, 5, 30, 0).unwrap());
    }

    #[test]
    fn converts_utc_to_fixed_offset_across_next_day() {
        let utc = DateTime::new(2026, 5, 10, 23, 30, 0).unwrap();

        let local = utc.to_fixed_offset(120).unwrap();

        assert_eq!(local, DateTime::new(2026, 5, 11, 1, 30, 0).unwrap());
    }

    #[test]
    fn converts_utc_to_fixed_offset_across_previous_day() {
        let utc = DateTime::new(2026, 5, 10, 0, 30, 0).unwrap();

        let local = utc.to_fixed_offset(-60).unwrap();

        assert_eq!(local, DateTime::new(2026, 5, 9, 23, 30, 0).unwrap());
    }

    #[test]
    fn datetimes_order_chronologically() {
        let earlier = DateTime::new(2026, 5, 10, 5, 59, 59).unwrap();
        let alarm = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();
        let later = DateTime::new(2026, 5, 11, 0, 0, 0).unwrap();

        assert!(alarm >= earlier);
        assert!(later > alarm);
        assert!(earlier < later);
    }

    #[test]
    fn rejects_fixed_offset_before_minimum_supported_date() {
        let utc = DateTime::new(1, 1, 1, 0, 30, 0).unwrap();

        let local = utc.to_fixed_offset(-60);

        assert_eq!(local, None);
    }

    #[test]
    fn rejects_minimum_offset_negation() {
        let local = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();

        let utc = DateTime::from_fixed_offset(local, i16::MIN);

        assert_eq!(utc, None);
    }

    #[test]
    fn rejects_invalid_datetime_values() {
        assert_eq!(DateTime::new(0, 1, 1, 0, 0, 0), None);
        assert_eq!(DateTime::new(2026, 2, 29, 0, 0, 0), None);
        assert_eq!(
            DateTime::new(2024, 2, 29, 0, 0, 0),
            Some(DateTime {
                date: Date {
                    year: 2024,
                    month: 2,
                    day: 29
                },
                time: Time {
                    hour: 0,
                    minute: 0,
                    second: 0
                },
            })
        );
        assert_eq!(DateTime::new(2026, 1, 1, 24, 0, 0), None);
    }

    #[test]
    fn daily_alarm_does_not_fire_before_target_time() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 }).unwrap();
        let utc = DateTime::new(2026, 5, 10, 5, 59, 59).unwrap();

        assert_eq!(alarm.check(utc), Some(AlarmDecision::Idle));
    }

    #[test]
    fn daily_alarm_fires_at_exact_target_time() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 }).unwrap();
        let utc = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();

        assert_eq!(alarm.check(utc), Some(AlarmDecision::Fire));
    }

    #[test]
    fn daily_alarm_fires_after_target_time_if_handler_runs_late() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 }).unwrap();
        let utc = DateTime::new(2026, 5, 10, 6, 12, 0).unwrap();

        assert_eq!(alarm.check(utc), Some(AlarmDecision::Fire));
    }

    #[test]
    fn daily_alarm_does_not_fire_twice_on_same_local_day() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 }).unwrap();
        let first = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();
        let second = DateTime::new(2026, 5, 10, 6, 30, 0).unwrap();

        assert_eq!(alarm.check(first), Some(AlarmDecision::Fire));
        assert_eq!(alarm.check(second), Some(AlarmDecision::Idle));
    }

    #[test]
    fn daily_alarm_can_seed_last_fired_day() {
        let last_fired = Date::new(2026, 5, 10).unwrap();
        let mut alarm = DailyAlarm::new_with_last_fired(
            6,
            0,
            LocalTimePolicy::FixedOffset { minutes: 0 },
            Some(last_fired),
        )
        .unwrap();
        let same_day = DateTime::new(2026, 5, 10, 6, 30, 0).unwrap();
        let next_day = DateTime::new(2026, 5, 11, 6, 0, 0).unwrap();

        assert_eq!(alarm.check(same_day), Some(AlarmDecision::Idle));
        assert_eq!(alarm.check(next_day), Some(AlarmDecision::Fire));
    }

    #[test]
    fn daily_alarm_fires_again_on_next_local_day() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 }).unwrap();
        let first_day = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();
        let next_day = DateTime::new(2026, 5, 11, 6, 0, 0).unwrap();

        assert_eq!(alarm.check(first_day), Some(AlarmDecision::Fire));
        assert_eq!(alarm.check(next_day), Some(AlarmDecision::Fire));
    }

    #[test]
    fn daily_alarm_guard_survives_backward_time_correction_same_local_day() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 }).unwrap();
        let original = DateTime::new(2026, 5, 10, 6, 10, 0).unwrap();
        let corrected = DateTime::new(2026, 5, 10, 6, 0, 1).unwrap();

        assert_eq!(alarm.check(original), Some(AlarmDecision::Fire));
        assert_eq!(alarm.check(corrected), Some(AlarmDecision::Idle));
    }

    #[test]
    fn daily_alarm_guard_survives_forward_time_correction_same_local_day() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 }).unwrap();
        let original = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();
        let corrected = DateTime::new(2026, 5, 10, 20, 0, 0).unwrap();

        assert_eq!(alarm.check(original), Some(AlarmDecision::Fire));
        assert_eq!(alarm.check(corrected), Some(AlarmDecision::Idle));
    }

    #[test]
    fn berlin_daily_alarm_fires_at_winter_local_target_time() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::EuropeBerlin).unwrap();
        let utc = DateTime::new(2026, 1, 10, 5, 0, 0).unwrap();

        assert_eq!(alarm.check(utc), Some(AlarmDecision::Fire));
    }

    #[test]
    fn berlin_daily_alarm_fires_at_summer_local_target_time() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::EuropeBerlin).unwrap();
        let utc = DateTime::new(2026, 7, 10, 4, 0, 0).unwrap();

        assert_eq!(alarm.check(utc), Some(AlarmDecision::Fire));
    }

    #[test]
    fn berlin_daily_alarm_guard_uses_berlin_local_day() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::EuropeBerlin).unwrap();
        let original = DateTime::new(2026, 7, 10, 4, 10, 0).unwrap();
        let corrected = DateTime::new(2026, 7, 10, 20, 0, 0).unwrap();

        assert_eq!(alarm.check(original), Some(AlarmDecision::Fire));
        assert_eq!(alarm.check(corrected), Some(AlarmDecision::Idle));
    }

    #[test]
    fn forward_ntp_correction_crossing_berlin_alarm_fires_once() {
        let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::EuropeBerlin).unwrap();
        let slow_rtc_before_alarm = DateTime::new(2026, 7, 10, 3, 59, 50).unwrap();
        let corrected_after_alarm = DateTime::new(2026, 7, 10, 4, 0, 10).unwrap();

        assert_eq!(
            alarm.check(slow_rtc_before_alarm),
            Some(AlarmDecision::Idle)
        );
        assert_eq!(
            alarm.check(corrected_after_alarm),
            Some(AlarmDecision::Fire)
        );
        assert_eq!(
            alarm.check(corrected_after_alarm),
            Some(AlarmDecision::Idle)
        );
    }

    #[test]
    fn next_alarm_utc_returns_today_when_before_local_alarm() {
        let utc_now = DateTime::new(2026, 5, 10, 4, 30, 0).unwrap();

        let next = next_alarm_utc(utc_now, 6, 0, 60).unwrap();

        assert_eq!(next, DateTime::new(2026, 5, 10, 5, 0, 0).unwrap());
    }

    #[test]
    fn next_alarm_utc_returns_tomorrow_when_at_local_alarm() {
        let utc_now = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();

        let next = next_alarm_utc(utc_now, 6, 0, 60).unwrap();

        assert_eq!(next, DateTime::new(2026, 5, 11, 5, 0, 0).unwrap());
    }

    #[test]
    fn next_alarm_utc_returns_tomorrow_when_after_local_alarm() {
        let utc_now = DateTime::new(2026, 5, 10, 5, 1, 0).unwrap();

        let next = next_alarm_utc(utc_now, 6, 0, 60).unwrap();

        assert_eq!(next, DateTime::new(2026, 5, 11, 5, 0, 0).unwrap());
    }

    #[test]
    fn next_alarm_utc_handles_positive_offset_across_utc_midnight() {
        let utc_now = DateTime::new(2026, 5, 10, 22, 30, 0).unwrap();

        let next = next_alarm_utc(utc_now, 0, 30, 120).unwrap();

        assert_eq!(next, DateTime::new(2026, 5, 11, 22, 30, 0).unwrap());
    }

    #[test]
    fn next_alarm_utc_handles_negative_offset_across_utc_midnight() {
        let utc_now = DateTime::new(2026, 5, 10, 1, 0, 0).unwrap();

        let next = next_alarm_utc(utc_now, 23, 30, -120).unwrap();

        assert_eq!(next, DateTime::new(2026, 5, 10, 1, 30, 0).unwrap());
    }
}
