#![cfg_attr(not(test), no_std)]

pub mod alarm;
pub mod clock;
pub mod config;
pub mod ntp;
pub mod servo;
pub mod timezone;

#[cfg(target_arch = "arm")]
pub mod rtc_alarm;

#[cfg(target_arch = "arm")]
pub mod rtc_clock;

#[cfg(target_arch = "arm")]
pub mod time_sync;

#[cfg(target_arch = "arm")]
pub mod wifi;
