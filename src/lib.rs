#![cfg_attr(not(test), no_std)]

pub mod clock;

#[cfg(target_arch = "arm")]
pub mod rtc_clock;
