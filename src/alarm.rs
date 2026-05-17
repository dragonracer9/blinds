use crate::clock::{AlarmDecision, DailyAlarm, DateTime};
use crate::timezone::{LocalTimePolicy, next_alarm_utc_for_policy};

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

#[cfg(test)]
mod tests {
    use crate::clock::{AlarmDecision, DailyAlarm, DateTime};
    use crate::timezone::LocalTimePolicy;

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
}
