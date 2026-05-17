use crate::clock::{AlarmDecision, DailyAlarm, DateTime};
use crate::timezone::{LocalTimePolicy, local_from_utc, next_alarm_utc_for_policy};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AlarmEvent {
    pub decision: AlarmDecision,
    pub next_alarm_utc: DateTime,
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
