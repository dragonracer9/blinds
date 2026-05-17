#![cfg_attr(target_arch = "arm", no_std)]
#![cfg_attr(target_arch = "arm", no_main)]

#[cfg(target_arch = "arm")]
use blinds::alarm::{handle_alarm_event, should_actuate, should_check_alarm_after_ntp_correction};
#[cfg(target_arch = "arm")]
use blinds::clock::{Clock, DailyAlarm, DateTime};
#[cfg(target_arch = "arm")]
use blinds::config::{CONFIG, initial_rtc_seed};
#[cfg(target_arch = "arm")]
use blinds::rtc_alarm;
#[cfg(target_arch = "arm")]
use blinds::rtc_clock::RtcClock;
#[cfg(all(
    target_arch = "arm",
    any(feature = "servo-bringup", feature = "alarm-servo")
))]
use blinds::servo::{
    NEUTRAL_SETTLE_MS, PWM_PERIOD_US, SERVO_PREFLIGHT_DELTA_US, SERVO_PREFLIGHT_HOLD_MS, Servo,
    validate_bringup_sequence,
};
#[cfg(target_arch = "arm")]
use blinds::time_sync;
#[cfg(target_arch = "arm")]
use blinds::timezone::next_alarm_utc_for_policy;
#[cfg(target_arch = "arm")]
use blinds::wifi::{self, WifiPeripherals};
#[cfg(target_arch = "arm")]
use defmt::{error, info};
#[cfg(target_arch = "arm")]
use defmt_rtt as _;
#[cfg(target_arch = "arm")]
use embassy_executor::Spawner;
#[cfg(target_arch = "arm")]
use embassy_futures::select::{Either, select};
#[cfg(target_arch = "arm")]
use embassy_time::{Duration, with_timeout};
#[cfg(target_arch = "arm")]
use panic_probe as _;

#[cfg(target_arch = "arm")]
#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let peripherals = embassy_rp::init(Default::default());
    let wifi_peripherals = WifiPeripherals {
        pio0: peripherals.PIO0,
        dma_ch0: peripherals.DMA_CH0,
        pin_23: peripherals.PIN_23,
        pin_24: peripherals.PIN_24,
        pin_25: peripherals.PIN_25,
        pin_29: peripherals.PIN_29,
    };
    let mut rtc = RtcClock::new(peripherals.RTC);
    let mut alarm = DailyAlarm::new(
        CONFIG.alarm.hour,
        CONFIG.alarm.minute,
        CONFIG.alarm.local_time_policy,
    )
    .unwrap();
    let mut scheduled_alarm_utc = None;

    info!("blinds firmware boot");

    #[cfg(all(target_arch = "arm", feature = "alarm-servo"))]
    let mut alarm_servo = {
        info!(
            "alarm servo enabled gpio={=u8} period_us={=u32} neutral_us={=u16} target_us={=u16} hold_ms={=u32} neutral_settle_ms={=u32}",
            CONFIG.servo.gpio_pin,
            PWM_PERIOD_US,
            CONFIG.servo.neutral_pulse_us,
            CONFIG.servo.target_pulse_us,
            CONFIG.servo.movement_duration_ms,
            NEUTRAL_SETTLE_MS
        );
        validate_bringup_sequence(
            CONFIG.servo.neutral_pulse_us,
            CONFIG.servo.target_pulse_us,
            CONFIG.servo.movement_duration_ms,
        )
        .expect("alarm servo config outside safety bounds");

        let mut servo = Servo::new_gpio16(
            peripherals.PWM_SLICE0,
            peripherals.PIN_16,
            CONFIG.servo.neutral_pulse_us,
        );
        servo
            .preflight_check(
                CONFIG.servo.neutral_pulse_us,
                SERVO_PREFLIGHT_DELTA_US,
                SERVO_PREFLIGHT_HOLD_MS,
                NEUTRAL_SETTLE_MS,
            )
            .await;
        servo.release_signal();
        info!("alarm servo preflight complete");
        servo
    };

    #[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
    {
        info!(
            "servo bring-up enabled gpio={=u8} period_us={=u32} neutral_us={=u16} target_us={=u16} hold_ms={=u32} neutral_settle_ms={=u32}",
            CONFIG.servo.gpio_pin,
            PWM_PERIOD_US,
            CONFIG.servo.neutral_pulse_us,
            CONFIG.servo.target_pulse_us,
            CONFIG.servo.movement_duration_ms,
            NEUTRAL_SETTLE_MS
        );
        validate_bringup_sequence(
            CONFIG.servo.neutral_pulse_us,
            CONFIG.servo.target_pulse_us,
            CONFIG.servo.movement_duration_ms,
        )
        .expect("servo bring-up config outside safety bounds");

        let mut servo = Servo::new_gpio16(
            peripherals.PWM_SLICE0,
            peripherals.PIN_16,
            CONFIG.servo.neutral_pulse_us,
        );
        servo
            .move_once(
                CONFIG.servo.neutral_pulse_us,
                CONFIG.servo.target_pulse_us,
                CONFIG.servo.movement_duration_ms,
                NEUTRAL_SETTLE_MS,
            )
            .await;
        servo.deactivate();
        info!("servo bring-up complete");
    }

    #[cfg(feature = "alarm-servo-test-fire")]
    info!("alarm servo test fire seed enabled");

    let seed = initial_rtc_seed();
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
                if let Some(next_alarm) = next_alarm_utc_for_policy(
                    now,
                    CONFIG.alarm.hour,
                    CONFIG.alarm.minute,
                    CONFIG.alarm.local_time_policy,
                ) {
                    match rtc.schedule_alarm_utc(next_alarm) {
                        Ok(()) => {
                            scheduled_alarm_utc = Some(next_alarm);
                            info!(
                                "rtc next alarm utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                                next_alarm.date.year,
                                next_alarm.date.month,
                                next_alarm.date.day,
                                next_alarm.time.hour,
                                next_alarm.time.minute,
                                next_alarm.time.second
                            );
                        }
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

    spawner.spawn(wifi::run(spawner, wifi_peripherals)).unwrap();

    loop {
        let alarm_wait = with_timeout(
            Duration::from_secs(CONFIG.rtc.status_log_interval_secs()),
            rtc_alarm::wait(),
        );

        match select(alarm_wait, time_sync::wait_ntp_utc()).await {
            Either::First(Ok(())) => {
                #[cfg(feature = "alarm-servo")]
                let processed =
                    process_rtc_alarm_event(&mut rtc, &mut alarm, &mut alarm_servo).await;
                #[cfg(not(feature = "alarm-servo"))]
                let processed = process_rtc_alarm_event(&mut rtc, &mut alarm).await;

                if let Some(next_alarm) = processed {
                    scheduled_alarm_utc = Some(next_alarm);
                }
            }
            Either::First(Err(_timeout)) => {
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
            }
            Either::Second(utc) => {
                rtc_alarm::disable();

                if rtc_alarm::try_take() {
                    #[cfg(feature = "alarm-servo")]
                    let processed =
                        process_rtc_alarm_event(&mut rtc, &mut alarm, &mut alarm_servo).await;
                    #[cfg(not(feature = "alarm-servo"))]
                    let processed = process_rtc_alarm_event(&mut rtc, &mut alarm).await;

                    if let Some(next_alarm) = processed {
                        scheduled_alarm_utc = Some(next_alarm);
                    }
                    rtc_alarm::disable();
                }

                if rtc_alarm_is_due_now(&rtc, scheduled_alarm_utc) {
                    #[cfg(feature = "alarm-servo")]
                    let processed =
                        process_rtc_alarm_event(&mut rtc, &mut alarm, &mut alarm_servo).await;
                    #[cfg(not(feature = "alarm-servo"))]
                    let processed = process_rtc_alarm_event(&mut rtc, &mut alarm).await;

                    if let Some(next_alarm) = processed {
                        scheduled_alarm_utc = Some(next_alarm);
                    }
                    rtc_alarm::disable();
                }

                rtc.clear_interrupt();

                if rtc_alarm_is_due_now(&rtc, scheduled_alarm_utc) {
                    #[cfg(feature = "alarm-servo")]
                    let processed =
                        process_rtc_alarm_event(&mut rtc, &mut alarm, &mut alarm_servo).await;
                    #[cfg(not(feature = "alarm-servo"))]
                    let processed = process_rtc_alarm_event(&mut rtc, &mut alarm).await;

                    if let Some(next_alarm) = processed {
                        scheduled_alarm_utc = Some(next_alarm);
                    }
                    rtc_alarm::disable();
                }

                rtc_alarm::reset();

                let should_check_alarm = rtc
                    .now_utc()
                    .and_then(|previous_utc| {
                        should_check_alarm_after_ntp_correction(
                            previous_utc,
                            utc,
                            CONFIG.alarm.local_time_policy,
                        )
                    })
                    .unwrap_or(false);

                let Some(next_alarm) = next_alarm_utc_for_policy(
                    utc,
                    CONFIG.alarm.hour,
                    CONFIG.alarm.minute,
                    CONFIG.alarm.local_time_policy,
                ) else {
                    error!("rtc next alarm calculation failed");
                    rtc_alarm::enable();
                    continue;
                };

                match rtc.try_set_utc(utc) {
                    Ok(()) => {
                        info!(
                            "rtc synced from ntp utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                            utc.date.year,
                            utc.date.month,
                            utc.date.day,
                            utc.time.hour,
                            utc.time.minute,
                            utc.time.second
                        );

                        match rtc.schedule_alarm_utc(next_alarm) {
                            Ok(()) => {
                                scheduled_alarm_utc = Some(next_alarm);
                                rtc_alarm::reset();

                                if should_check_alarm {
                                    let Some(decision) = alarm.check(utc) else {
                                        error!("alarm check failed after ntp correction");
                                        rtc_alarm::enable();
                                        continue;
                                    };

                                    if should_actuate(decision) {
                                        info!(
                                            "alarm fired after ntp correction utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                                            utc.date.year,
                                            utc.date.month,
                                            utc.date.day,
                                            utc.time.hour,
                                            utc.time.minute,
                                            utc.time.second
                                        );

                                        #[cfg(feature = "alarm-servo")]
                                        {
                                            alarm_servo
                                                .move_once(
                                                    CONFIG.servo.neutral_pulse_us,
                                                    CONFIG.servo.target_pulse_us,
                                                    CONFIG.servo.movement_duration_ms,
                                                    NEUTRAL_SETTLE_MS,
                                                )
                                                .await;
                                            alarm_servo.release_signal();
                                            info!(
                                                "alarm servo movement complete after ntp correction"
                                            );
                                        }
                                    }
                                }

                                info!(
                                    "rtc next alarm utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                                    next_alarm.date.year,
                                    next_alarm.date.month,
                                    next_alarm.date.day,
                                    next_alarm.time.hour,
                                    next_alarm.time.minute,
                                    next_alarm.time.second
                                );
                                rtc_alarm::enable();
                            }
                            Err(_) => {
                                error!("rtc alarm reschedule failed after clear");
                                scheduled_alarm_utc = None;
                                rtc_alarm::enable();
                            }
                        }
                    }
                    Err(_) => {
                        error!("rtc ntp sync failed after clear");
                        scheduled_alarm_utc = None;
                        rtc_alarm::enable();
                    }
                }
            }
        }
    }
}

#[cfg(target_arch = "arm")]
async fn process_rtc_alarm_event(
    rtc: &mut RtcClock<'_>,
    alarm: &mut DailyAlarm,
    #[cfg(feature = "alarm-servo")] servo: &mut Servo<'_>,
) -> Option<DateTime> {
    info!("rtc alarm irq");

    rtc.clear_interrupt();

    if let Some(now) = rtc.now_utc() {
        match handle_alarm_event(
            alarm,
            now,
            CONFIG.alarm.hour,
            CONFIG.alarm.minute,
            CONFIG.alarm.local_time_policy,
        ) {
            Some(event) => {
                if should_actuate(event.decision) {
                    info!(
                        "alarm fired utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                        now.date.year,
                        now.date.month,
                        now.date.day,
                        now.time.hour,
                        now.time.minute,
                        now.time.second
                    );

                    #[cfg(feature = "alarm-servo")]
                    {
                        servo
                            .move_once(
                                CONFIG.servo.neutral_pulse_us,
                                CONFIG.servo.target_pulse_us,
                                CONFIG.servo.movement_duration_ms,
                                NEUTRAL_SETTLE_MS,
                            )
                            .await;
                        servo.release_signal();
                        info!("alarm servo movement complete");
                    }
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
                        Some(event.next_alarm_utc)
                    }
                    Err(_) => {
                        error!("rtc alarm schedule failed");
                        rtc_alarm::enable();
                        None
                    }
                }
            }
            None => {
                error!("alarm event handling failed");
                rtc_alarm::enable();
                None
            }
        }
    } else {
        error!("rtc now unavailable");
        rtc_alarm::enable();
        None
    }
}

#[cfg(target_arch = "arm")]
fn rtc_alarm_is_due_now(rtc: &RtcClock<'_>, scheduled_alarm_utc: Option<DateTime>) -> bool {
    rtc.now_utc()
        .zip(scheduled_alarm_utc)
        .map(|(now, scheduled_alarm)| now >= scheduled_alarm)
        .unwrap_or(false)
}

#[cfg(not(target_arch = "arm"))]
fn main() {}
