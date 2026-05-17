use embassy_rp::bind_interrupts;
use embassy_rp::interrupt::{self, InterruptExt};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;

static RTC_ALARM_SIGNAL: Signal<CriticalSectionRawMutex, ()> = Signal::new();

pub struct RtcAlarmInterruptHandler;

impl interrupt::typelevel::Handler<interrupt::typelevel::RTC_IRQ> for RtcAlarmInterruptHandler {
    unsafe fn on_interrupt() {
        interrupt::RTC_IRQ.disable();
        RTC_ALARM_SIGNAL.signal(());
    }
}

bind_interrupts!(pub struct RtcAlarmIrqs {
    RTC_IRQ => RtcAlarmInterruptHandler;
});

pub fn enable() {
    interrupt::RTC_IRQ.unpend();
    unsafe {
        interrupt::RTC_IRQ.enable();
    }
}

pub fn disable() {
    interrupt::RTC_IRQ.disable();
}

pub fn reset() {
    RTC_ALARM_SIGNAL.reset();
}

pub fn try_take() -> bool {
    RTC_ALARM_SIGNAL.try_take().is_some()
}

pub async fn wait() {
    RTC_ALARM_SIGNAL.wait().await;
}
