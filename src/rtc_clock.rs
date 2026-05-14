use crate::clock::{Clock, DateTime as AppDateTime};
use embassy_rp::peripherals::RTC;
use embassy_rp::rtc::{DateTime as EmbassyDateTime, DateTimeFilter, DayOfWeek, Rtc, RtcError};

pub struct RtcClock<'d> {
    rtc: Rtc<'d, RTC>,
}

impl<'d> RtcClock<'d> {
    pub fn new(rtc: RTC) -> Self {
        Self { rtc: Rtc::new(rtc) }
    }

    pub fn try_set_utc(&mut self, utc: AppDateTime) -> Result<(), RtcClockError> {
        let dt = to_embassy_datetime(utc)?;
        self.rtc.set_datetime(dt).map_err(RtcClockError::from)
    }

    pub fn schedule_alarm_utc(&mut self, utc: AppDateTime) -> Result<(), RtcClockError> {
        let dt = to_embassy_datetime(utc)?;
        let filter = DateTimeFilter::default()
            .year(dt.year)
            .month(dt.month)
            .day(dt.day)
            .hour(dt.hour)
            .minute(dt.minute)
            .second(dt.second);

        self.rtc.schedule_alarm(filter);
        Ok(())
    }

    pub fn clear_interrupt(&mut self) {
        self.rtc.clear_interrupt();
    }

    pub fn is_running(&self) -> bool {
        self.rtc.is_running()
    }
}

impl Clock for RtcClock<'_> {
    fn now_utc(&self) -> Option<AppDateTime> {
        let dt = self.rtc.now().ok()?;
        from_embassy_datetime(dt)
    }

    fn set_utc(&mut self, utc: AppDateTime) {
        let _ = self.try_set_utc(utc);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtcClockError {
    InvalidDateTime,
    Hardware,
}

impl From<RtcError> for RtcClockError {
    fn from(_: RtcError) -> Self {
        Self::Hardware
    }
}

pub fn to_embassy_datetime(dt: AppDateTime) -> Result<EmbassyDateTime, RtcClockError> {
    if dt.date.year > 4095
        || dt.date.month == 0
        || dt.date.month > 12
        || dt.date.day == 0
        || dt.date.day > 31
        || dt.time.hour > 23
        || dt.time.minute > 59
        || dt.time.second > 59
    {
        return Err(RtcClockError::InvalidDateTime);
    }

    Ok(EmbassyDateTime {
        year: dt.date.year,
        month: dt.date.month,
        day: dt.date.day,
        day_of_week: DayOfWeek::Sunday,
        hour: dt.time.hour,
        minute: dt.time.minute,
        second: dt.time.second,
    })
}

pub fn from_embassy_datetime(dt: EmbassyDateTime) -> Option<AppDateTime> {
    AppDateTime::new(dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second)
}
