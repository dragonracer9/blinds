#![cfg(target_arch = "arm")]

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;

use crate::clock::DateTime;

static NTP_UTC: Signal<CriticalSectionRawMutex, DateTime> = Signal::new();

pub fn signal_ntp_utc(utc: DateTime) {
    NTP_UTC.signal(utc);
}

pub async fn wait_ntp_utc() -> DateTime {
    NTP_UTC.wait().await
}
