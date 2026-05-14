use crate::clock::{AlarmDecision, DailyAlarm, DateTime, next_alarm_utc};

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
    utc_offset_minutes: i16,
) -> Option<AlarmEvent> {
    Some(AlarmEvent {
        decision: alarm.check(utc_now)?,
        next_alarm_utc: next_alarm_utc(utc_now, alarm_hour, alarm_minute, utc_offset_minutes)?,
    })
}

#[cfg(test)]
mod tests {
    use crate::clock::{AlarmDecision, DailyAlarm, DateTime};

    #[test]
    fn alarm_event_fires_once_and_schedules_next_alarm() {
        let mut alarm = DailyAlarm::new(6, 0, 0).unwrap();
        let now = DateTime::new(2026, 5, 10, 6, 0, 0).unwrap();

        let event = super::handle_alarm_event(&mut alarm, now, 6, 0, 0).unwrap();

        assert_eq!(event.decision, AlarmDecision::Fire);
        assert_eq!(
            event.next_alarm_utc,
            DateTime::new(2026, 5, 11, 6, 0, 0).unwrap()
        );

        let repeated = super::handle_alarm_event(&mut alarm, now, 6, 0, 0).unwrap();

        assert_eq!(repeated.decision, AlarmDecision::Idle);
        assert_eq!(
            repeated.next_alarm_utc,
            DateTime::new(2026, 5, 11, 6, 0, 0).unwrap()
        );
    }
}
