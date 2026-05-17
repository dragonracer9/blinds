#![cfg_attr(not(test), no_std)]

#[cfg(all(
    feature = "alarm-servo-test-fire",
    not(blinds_allow_alarm_servo_test_fire)
))]
compile_error!(
    "feature `alarm-servo-test-fire` is hardware-only and requires BLINDS_ALLOW_ALARM_SERVO_TEST_FIRE=1"
);

pub mod alarm;
pub mod clock;
pub mod config;
pub mod ntp;
pub mod servo;
pub mod status_led;
pub mod timezone;

#[cfg(target_arch = "arm")]
pub mod rtc_alarm;

#[cfg(target_arch = "arm")]
pub mod rtc_clock;

#[cfg(target_arch = "arm")]
pub mod time_sync;

#[cfg(target_arch = "arm")]
pub mod wifi;
