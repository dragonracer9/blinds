#![cfg_attr(target_arch = "arm", no_std)]
#![cfg_attr(target_arch = "arm", no_main)]

#[cfg(target_arch = "arm")]
use blinds::alarm::handle_alarm_event;
#[cfg(target_arch = "arm")]
use blinds::clock::{AlarmDecision, Clock, DailyAlarm, DateTime, next_alarm_utc};
#[cfg(target_arch = "arm")]
use blinds::rtc_alarm;
#[cfg(target_arch = "arm")]
use blinds::rtc_clock::RtcClock;
#[cfg(target_arch = "arm")]
use defmt::{error, info};
#[cfg(target_arch = "arm")]
use defmt_rtt as _;
#[cfg(target_arch = "arm")]
use embassy_executor::Spawner;
#[cfg(target_arch = "arm")]
use embassy_time::{Duration, with_timeout};
#[cfg(target_arch = "arm")]
use panic_probe as _;

#[cfg(target_arch = "arm")]
const STATUS_LOG_INTERVAL_SECS: u64 = if cfg!(debug_assertions) { 1 } else { 30 };
#[cfg(target_arch = "arm")]
const ALARM_HOUR: u8 = 6;
#[cfg(target_arch = "arm")]
const ALARM_MINUTE: u8 = 0;
#[cfg(target_arch = "arm")]
const UTC_OFFSET_MINUTES: i16 = 0;

#[cfg(target_arch = "arm")]
#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let peripherals = embassy_rp::init(Default::default());
    let mut rtc = RtcClock::new(peripherals.RTC);
    let mut alarm = DailyAlarm::new(ALARM_HOUR, ALARM_MINUTE, UTC_OFFSET_MINUTES).unwrap();

    info!("blinds firmware boot");

    let seed = DateTime::new(2026, 5, 10, 5, 59, 50).unwrap();
    match rtc.try_set_utc(seed) {
        Ok(()) => {
            info!(
                "rtc seeded utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                seed.date.year,
                seed.date.month,
                seed.date.day,
                seed.time.hour,
                seed.time.minute,
                seed.time.second
            );

            if let Some(now) = rtc.now_utc() {
                if let Some(next_alarm) =
                    next_alarm_utc(now, ALARM_HOUR, ALARM_MINUTE, UTC_OFFSET_MINUTES)
                {
                    match rtc.schedule_alarm_utc(next_alarm) {
                        Ok(()) => info!(
                            "rtc next alarm utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                            next_alarm.date.year,
                            next_alarm.date.month,
                            next_alarm.date.day,
                            next_alarm.time.hour,
                            next_alarm.time.minute,
                            next_alarm.time.second
                        ),
                        Err(_) => error!("rtc alarm schedule failed"),
                    }
                } else {
                    error!("rtc next alarm calculation failed");
                }
            } else {
                error!("rtc now unavailable after seed");
            }
        }
        Err(_) => error!("rtc seed failed"),
    }

    rtc_alarm::enable();

    loop {
        if with_timeout(
            Duration::from_secs(STATUS_LOG_INTERVAL_SECS),
            rtc_alarm::wait(),
        )
        .await
        .is_err()
        {
            if let Some(now) = rtc.now_utc() {
                info!(
                    "rtc now utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                    now.date.year,
                    now.date.month,
                    now.date.day,
                    now.time.hour,
                    now.time.minute,
                    now.time.second
                );
            } else {
                error!("rtc now unavailable");
            }

            continue;
        }

        info!("rtc alarm irq");

        rtc.clear_interrupt();

        if let Some(now) = rtc.now_utc() {
            match handle_alarm_event(
                &mut alarm,
                now,
                ALARM_HOUR,
                ALARM_MINUTE,
                UTC_OFFSET_MINUTES,
            ) {
                Some(event) => {
                    if event.decision == AlarmDecision::Fire {
                        info!(
                            "alarm fired utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                            now.date.year,
                            now.date.month,
                            now.date.day,
                            now.time.hour,
                            now.time.minute,
                            now.time.second
                        );
                    }

                    match rtc.schedule_alarm_utc(event.next_alarm_utc) {
                        Ok(()) => {
                            info!(
                                "rtc next alarm utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                                event.next_alarm_utc.date.year,
                                event.next_alarm_utc.date.month,
                                event.next_alarm_utc.date.day,
                                event.next_alarm_utc.time.hour,
                                event.next_alarm_utc.time.minute,
                                event.next_alarm_utc.time.second
                            );
                            rtc_alarm::enable();
                        }
                        Err(_) => error!("rtc alarm schedule failed"),
                    }
                }
                None => error!("alarm event handling failed"),
            }
        } else {
            error!("rtc now unavailable");
        }
    }
}

#[cfg(not(target_arch = "arm"))]
fn main() {}
