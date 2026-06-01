use crate::clock::{AlarmDecision, DailyAlarm, DateTime};
use crate::config::AlarmConfig;
use crate::timezone::{LocalTimePolicy, local_from_utc, next_alarm_utc_for_policy};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AlarmEvent {
    pub decision: AlarmDecision,
    pub next_alarm_utc: DateTime,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MultiAlarmEvent<const N: usize> {
    pub fired_count: usize,
    pub fired_target_pulse_us: [Option<u16>; N],
    pub next_alarm_utc: DateTime,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScheduledDailyAlarm {
    config: AlarmConfig,
    alarm: DailyAlarm,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MultiAlarmSchedule<const N: usize> {
    alarms: [ScheduledDailyAlarm; N],
}

impl<const N: usize> MultiAlarmSchedule<N> {
    pub fn new(configs: [AlarmConfig; N]) -> Option<Self> {
        for config in configs {
            DailyAlarm::new(config.hour, config.minute, config.local_time_policy)?;
        }

        Some(Self {
            alarms: configs.map(|config| ScheduledDailyAlarm {
                config,
                alarm: DailyAlarm::new(config.hour, config.minute, config.local_time_policy)
                    .unwrap(),
            }),
        })
    }

    pub fn next_alarm_utc(&self, utc_now: DateTime) -> Option<DateTime> {
        self.alarms
            .iter()
            .filter_map(|alarm| {
                next_alarm_utc_for_policy(
                    utc_now,
                    alarm.config.hour,
                    alarm.config.minute,
                    alarm.config.local_time_policy,
                )
            })
            .min()
    }

    pub fn handle_alarm_event(&mut self, utc_now: DateTime) -> Option<MultiAlarmEvent<N>> {
        let mut fired_count = 0;
        let mut fired_target_pulse_us = [None; N];

        for (index, alarm) in self.alarms.iter_mut().enumerate() {
            if should_actuate(alarm.alarm.check(utc_now)?) {
                fired_count += 1;
                fired_target_pulse_us[index] = Some(alarm.config.target_pulse_us);
            }
        }

        Some(MultiAlarmEvent {
            fired_count,
            fired_target_pulse_us,
            next_alarm_utc: self.next_alarm_utc(utc_now)?,
        })
    }

    pub fn should_check_after_ntp_correction(
        &self,
        previous_utc: DateTime,
        corrected_utc: DateTime,
    ) -> Option<bool> {
        let mut should_check = false;

        for alarm in self.alarms {
            should_check |= should_check_alarm_after_ntp_correction(
                previous_utc,
                corrected_utc,
                alarm.config.local_time_policy,
            )?;
        }

        Some(should_check)
    }
}

pub fn handle_alarm_event(
    alarm: &mut DailyAlarm,
    utc_now: DateTime,
    alarm_hour: u8,
    alarm_minute: u8,
    local_time_policy: LocalTimePolicy,
) -> Option<AlarmEvent> {
    let next_alarm_utc =
        next_alarm_utc_for_policy(utc_now, alarm_hour, alarm_minute, local_time_policy)?;

    Some(AlarmEvent {
        decision: alarm.check(utc_now)?,
        next_alarm_utc,
    })
}

pub fn should_actuate(decision: AlarmDecision) -> bool {
    decision == AlarmDecision::Fire
}

pub fn should_check_alarm_after_ntp_correction(
    previous_utc: DateTime,
    corrected_utc: DateTime,
    local_time_policy: LocalTimePolicy,
) -> Option<bool> {
    let previous_local = local_from_utc(previous_utc, local_time_policy)?;
    let corrected_local = local_from_utc(corrected_utc, local_time_policy)?;

    Some(previous_local.date == corrected_local.date)
}

#[cfg(test)]
mod tests {
    use crate::clock::{AlarmDecision, DailyAlarm, DateTime};
    use crate::config::AlarmConfig;
    use crate::timezone::LocalTimePolicy;

    #[test]
    fn fire_decision_requests_actuation() {
        assert!(super::should_actuate(AlarmDecision::Fire));
    }

    #[test]
    fn idle_decision_does_not_request_actuation() {
        assert!(!super::should_actuate(AlarmDecision::Idle));
    }

    #[test]
    fn alarm_event_fires_once_and_schedules_next_alarm() {
        let policy = LocalTimePolicy::FixedOffset { minutes: 0 };
        let mut alarm = DailyAlarm::new(6, 0, policy).unwrap();
        let now = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();

        let event = super::handle_alarm_event(&mut alarm, now, 6, 0, policy).unwrap();

        assert_eq!(event.decision, AlarmDecision::Fire);
        assert_eq!(
            event.next_alarm_utc,
            DateTime::new(2026, 5, 11, 6, 0, 0).unwrap()
        );

        let repeated = super::handle_alarm_event(&mut alarm, now, 6, 0, policy).unwrap();

        assert_eq!(repeated.decision, AlarmDecision::Idle);
        assert_eq!(
            repeated.next_alarm_utc,
            DateTime::new(2026, 5, 11, 6, 0, 0).unwrap()
        );
    }

    #[test]
    fn multi_alarm_schedule_fires_due_alarm_then_schedules_next_alarm() {
        let policy = LocalTimePolicy::FixedOffset { minutes: 0 };
        let mut schedule = super::MultiAlarmSchedule::new([
            AlarmConfig {
                hour: 6,
                minute: 0,
                local_time_policy: policy,
                target_pulse_us: 1700,
            },
            AlarmConfig {
                hour: 18,
                minute: 0,
                local_time_policy: policy,
                target_pulse_us: 1300,
            },
        ])
        .unwrap();

        let before_first = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();
        assert_eq!(
            schedule.next_alarm_utc(before_first),
            Some(DateTime::new(2026, 5, 10, 6, 0, 0).unwrap())
        );

        let first_fire = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();
        assert_eq!(
            schedule.handle_alarm_event(first_fire),
            Some(super::MultiAlarmEvent {
                fired_count: 1,
                fired_target_pulse_us: [Some(1700), None],
                next_alarm_utc: DateTime::new(2026, 5, 10, 18, 0, 0).unwrap(),
            })
        );

        assert_eq!(
            schedule.handle_alarm_event(first_fire),
            Some(super::MultiAlarmEvent {
                fired_count: 0,
                fired_target_pulse_us: [None, None],
                next_alarm_utc: DateTime::new(2026, 5, 10, 18, 0, 0).unwrap(),
            })
        );
    }

    #[test]
    fn multi_alarm_schedule_rejects_invalid_alarm_config() {
        let schedule = super::MultiAlarmSchedule::new([AlarmConfig {
            hour: 24,
            minute: 0,
            local_time_policy: LocalTimePolicy::FixedOffset { minutes: 0 },
            target_pulse_us: 1700,
        }]);

        assert_eq!(schedule, None);
    }

    #[test]
    fn multi_alarm_event_reports_fired_alarm_target_pulse() {
        let policy = LocalTimePolicy::FixedOffset { minutes: 0 };
        let mut schedule = super::MultiAlarmSchedule::new([
            AlarmConfig {
                hour: 6,
                minute: 0,
                local_time_policy: policy,
                target_pulse_us: 1700,
            },
            AlarmConfig {
                hour: 7,
                minute: 30,
                local_time_policy: policy,
                target_pulse_us: 1300,
            },
        ])
        .unwrap();

        let first_event = schedule
            .handle_alarm_event(DateTime::new(2026, 5, 10, 6, 0, 0).unwrap())
            .unwrap();
        assert_eq!(first_event.fired_target_pulse_us, [Some(1700), None]);

        let event = schedule
            .handle_alarm_event(DateTime::new(2026, 5, 10, 7, 30, 0).unwrap())
            .unwrap();

        assert_eq!(event.fired_target_pulse_us, [None, Some(1300)]);
    }

    #[test]
    fn ntp_correction_same_local_day_can_check_alarm() {
        let policy = LocalTimePolicy::EuropeBerlin;
        let slow_rtc = DateTime::new(2026, 7, 10, 3, 59, 50).unwrap();
        let corrected = DateTime::new(2026, 7, 10, 4, 0, 10).unwrap();

        assert_eq!(
            super::should_check_alarm_after_ntp_correction(slow_rtc, corrected, policy),
            Some(true)
        );
    }

    #[test]
    fn ntp_correction_across_local_dates_skips_catch_up_alarm() {
        let policy = LocalTimePolicy::EuropeBerlin;
        let stale_seed = DateTime::new(2026, 5, 10, 6, 0, 1).unwrap();
        let corrected = DateTime::new(2026, 5, 17, 10, 35, 3).unwrap();

        assert_eq!(
            super::should_check_alarm_after_ntp_correction(stale_seed, corrected, policy),
            Some(false)
        );
    }
}
