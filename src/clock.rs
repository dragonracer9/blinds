#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        if year == 0 {
            return None;
        }

        if month == 0 || month > 12 {
            return None;
        }

        if day == 0 || day > days_in_month(year, month) {
            return None;
        }

        Some(Self { year, month, day })
    }

    pub(crate) fn add_days(self, days: i32) -> Option<Self> {
        let mut date = self;

        if days >= 0 {
            for _ in 0..days {
                date = date.next_day()?;
            }
        } else {
            for _ in days..0 {
                date = date.previous_day()?;
            }
        }

        Some(date)
    }

    fn next_day(self) -> Option<Self> {
        let days_this_month = days_in_month(self.year, self.month);

        if self.day < days_this_month {
            return Some(Self {
                day: self.day + 1,
                ..self
            });
        }

        if self.month < 12 {
            return Some(Self {
                month: self.month + 1,
                day: 1,
                ..self
            });
        }

        Some(Self {
            year: self.year.checked_add(1)?,
            month: 1,
            day: 1,
        })
    }

    fn previous_day(self) -> Option<Self> {
        if self.day > 1 {
            return Some(Self {
                day: self.day - 1,
                ..self
            });
        }

        if self.month > 1 {
            let previous_month = self.month - 1;

            return Some(Self {
                month: previous_month,
                day: days_in_month(self.year, previous_month),
                ..self
            });
        }

        let previous_year = self.year.checked_sub(1)?;
        if previous_year == 0 {
            return None;
        }

        Some(Self {
            year: previous_year,
            month: 12,
            day: days_in_month(previous_year, 12),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Time {
    pub fn new(hour: u8, minute: u8, second: u8) -> Option<Self> {
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }

        Some(Self {
            hour,
            minute,
            second,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DateTime {
    pub date: Date,
    pub time: Time,
}

impl DateTime {
    pub fn new(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<Self> {
        Some(Self {
            date: Date::new(year, month, day)?,
            time: Time::new(hour, minute, second)?,
        })
    }

    pub fn to_fixed_offset(self, offset_minutes: i16) -> Option<Self> {
        let total_minutes = i32::from(self.time.hour) * 60
            + i32::from(self.time.minute)
            + i32::from(offset_minutes);
        let day_offset = total_minutes.div_euclid(24 * 60);
        let local_minute_of_day = total_minutes.rem_euclid(24 * 60);

        Some(Self {
            date: self.date.add_days(day_offset)?,
            time: Time {
                hour: (local_minute_of_day / 60) as u8,
                minute: (local_minute_of_day % 60) as u8,
                second: self.time.second,
            },
        })
    }
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_utc_to_fixed_offset_without_date_change() {
        let utc = DateTime::new(2026, 5, 10, 4, 30, 0).unwrap();

        let local = utc.to_fixed_offset(60).unwrap();

        assert_eq!(local, DateTime::new(2026, 5, 10, 5, 30, 0).unwrap());
    }

    #[test]
    fn converts_utc_to_fixed_offset_across_next_day() {
        let utc = DateTime::new(2026, 5, 10, 23, 30, 0).unwrap();

        let local = utc.to_fixed_offset(120).unwrap();

        assert_eq!(local, DateTime::new(2026, 5, 11, 1, 30, 0).unwrap());
    }

    #[test]
    fn converts_utc_to_fixed_offset_across_previous_day() {
        let utc = DateTime::new(2026, 5, 10, 0, 30, 0).unwrap();

        let local = utc.to_fixed_offset(-60).unwrap();

        assert_eq!(local, DateTime::new(2026, 5, 9, 23, 30, 0).unwrap());
    }

    #[test]
    fn rejects_fixed_offset_before_minimum_supported_date() {
        let utc = DateTime::new(1, 1, 1, 0, 30, 0).unwrap();

        let local = utc.to_fixed_offset(-60);

        assert_eq!(local, None);
    }

    #[test]
    fn rejects_invalid_datetime_values() {
        assert_eq!(DateTime::new(0, 1, 1, 0, 0, 0), None);
        assert_eq!(DateTime::new(2026, 2, 29, 0, 0, 0), None);
        assert_eq!(
            DateTime::new(2024, 2, 29, 0, 0, 0),
            Some(DateTime {
                date: Date {
                    year: 2024,
                    month: 2,
                    day: 29
                },
                time: Time {
                    hour: 0,
                    minute: 0,
                    second: 0
                },
            })
        );
        assert_eq!(DateTime::new(2026, 1, 1, 24, 0, 0), None);
    }
}
