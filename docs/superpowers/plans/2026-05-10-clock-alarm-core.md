# Clock Alarm Core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a host-testable Rust clock/alarm core that decides when the 06:00 fixed-offset daily alarm fires and calculates the next UTC time to program into the RP2040 RTC alarm.

**Architecture:** Keep all clock logic in a library module that has no embedded hardware dependencies. `DateTime` stores UTC or fixed-offset local calendar values, `DailyAlarm` owns the once-per-local-day firing guard, and `next_alarm_utc` calculates the next candidate RTC alarm time. The current `main.rs` remains a placeholder binary until embedded runtime work begins.

**Tech Stack:** Rust 2024 edition, standard `cargo test` host tests, no external crates in this first slice.

---

## File Structure

- Create `src/lib.rs`: exposes the `clock` module from the crate library.
- Create `src/clock.rs`: owns `DateTime`, `Date`, `Time`, `Clock` trait, `DailyAlarm`, `AlarmDecision`, fixed-offset conversion, date arithmetic, and next RTC alarm calculation.
- Keep `src/main.rs`: unchanged placeholder binary for now.
- Modify `Cargo.toml`: no dependency changes for this slice.

---

### Task 1: Add UTC-to-Fixed-Offset Date/Time Conversion

**Files:**
- Create: `src/lib.rs`
- Create: `src/clock.rs`

- [ ] **Step 1: Write the failing tests**

Create `src/lib.rs`:

```rust
pub mod clock;
```

Create `src/clock.rs`:

```rust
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
    fn rejects_invalid_datetime_values() {
        assert_eq!(DateTime::new(2026, 2, 29, 0, 0, 0), None);
        assert_eq!(DateTime::new(2024, 2, 29, 0, 0, 0), Some(DateTime {
            date: Date { year: 2024, month: 2, day: 29 },
            time: Time { hour: 0, minute: 0, second: 0 },
        }));
        assert_eq!(DateTime::new(2026, 1, 1, 24, 0, 0), None);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run:

```bash
cargo test
```

Expected: FAIL with missing type/function errors for `DateTime`, `Date`, and `Time`.

- [ ] **Step 3: Implement minimal date/time types and conversion**

Replace `src/clock.rs` with:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub date: Date,
    pub time: Time,
}

impl DateTime {
    pub fn new(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<Self> {
        let date = Date::new(year, month, day)?;
        let time = Time::new(hour, minute, second)?;
        Some(Self { date, time })
    }

    pub fn to_fixed_offset(self, offset_minutes: i16) -> Option<Self> {
        let day_seconds = 24 * 60 * 60;
        let seconds = i32::from(self.time.hour) * 3600
            + i32::from(self.time.minute) * 60
            + i32::from(self.time.second)
            + i32::from(offset_minutes) * 60;

        let day_delta = seconds.div_euclid(day_seconds);
        let local_seconds = seconds.rem_euclid(day_seconds);
        let date = self.date.add_days(day_delta)?;
        let time = Time {
            hour: (local_seconds / 3600) as u8,
            minute: ((local_seconds % 3600) / 60) as u8,
            second: (local_seconds % 60) as u8,
        };

        Some(Self { date, time })
    }
}

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        if year == 0 || !(1..=12).contains(&month) {
            return None;
        }

        let max_day = days_in_month(year, month);
        if day == 0 || day > max_day {
            return None;
        }

        Some(Self { year, month, day })
    }

    pub fn add_days(self, days: i32) -> Option<Self> {
        let mut year = i32::from(self.year);
        let mut month = self.month;
        let mut day = i32::from(self.day) + days;

        loop {
            if day < 1 {
                if month == 1 {
                    year -= 1;
                    month = 12;
                } else {
                    month -= 1;
                }

                if year < 1 || year > i32::from(u16::MAX) {
                    return None;
                }

                day += i32::from(days_in_month(year as u16, month));
            } else {
                let month_days = i32::from(days_in_month(year as u16, month));
                if day <= month_days {
                    break;
                }

                day -= month_days;
                if month == 12 {
                    year += 1;
                    month = 1;
                } else {
                    month += 1;
                }

                if year < 1 || year > i32::from(u16::MAX) {
                    return None;
                }
            }
        }

        Date::new(year as u16, month, day as u8)
    }
}

impl Time {
    pub fn new(hour: u8, minute: u8, second: u8) -> Option<Self> {
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }

        Some(Self { hour, minute, second })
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
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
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
    fn rejects_invalid_datetime_values() {
        assert_eq!(DateTime::new(2026, 2, 29, 0, 0, 0), None);
        assert_eq!(DateTime::new(2024, 2, 29, 0, 0, 0), Some(DateTime {
            date: Date { year: 2024, month: 2, day: 29 },
            time: Time { hour: 0, minute: 0, second: 0 },
        }));
        assert_eq!(DateTime::new(2026, 1, 1, 24, 0, 0), None);
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run:

```bash
cargo test
```

Expected: PASS, 4 tests passed.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/clock.rs
git commit -m "Add clock date time conversion"
```

---

### Task 2: Add Daily Alarm Once-Per-Local-Day Logic

**Files:**
- Modify: `src/clock.rs`

- [ ] **Step 1: Add failing alarm tests**

Append these tests inside the existing `#[cfg(test)] mod tests` in `src/clock.rs`:

```rust
#[test]
fn daily_alarm_does_not_fire_before_target_time() {
    let mut alarm = DailyAlarm::new(6, 0, 60).unwrap();
    let utc = DateTime::new(2026, 5, 10, 4, 59, 59).unwrap();

    assert_eq!(alarm.check(utc), Some(AlarmDecision::Idle));
}

#[test]
fn daily_alarm_fires_at_exact_target_time() {
    let mut alarm = DailyAlarm::new(6, 0, 60).unwrap();
    let utc = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();

    assert_eq!(alarm.check(utc), Some(AlarmDecision::Fire));
}

#[test]
fn daily_alarm_fires_after_target_time_if_handler_runs_late() {
    let mut alarm = DailyAlarm::new(6, 0, 60).unwrap();
    let utc = DateTime::new(2026, 5, 10, 5, 12, 0).unwrap();

    assert_eq!(alarm.check(utc), Some(AlarmDecision::Fire));
}

#[test]
fn daily_alarm_does_not_fire_twice_on_same_local_day() {
    let mut alarm = DailyAlarm::new(6, 0, 60).unwrap();
    let first = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();
    let second = DateTime::new(2026, 5, 10, 5, 30, 0).unwrap();

    assert_eq!(alarm.check(first), Some(AlarmDecision::Fire));
    assert_eq!(alarm.check(second), Some(AlarmDecision::Idle));
}

#[test]
fn daily_alarm_fires_again_on_next_local_day() {
    let mut alarm = DailyAlarm::new(6, 0, 60).unwrap();
    let first_day = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();
    let next_day = DateTime::new(2026, 5, 11, 5, 0, 0).unwrap();

    assert_eq!(alarm.check(first_day), Some(AlarmDecision::Fire));
    assert_eq!(alarm.check(next_day), Some(AlarmDecision::Fire));
}

#[test]
fn daily_alarm_guard_survives_backward_time_correction_same_local_day() {
    let mut alarm = DailyAlarm::new(6, 0, 60).unwrap();
    let original = DateTime::new(2026, 5, 10, 5, 10, 0).unwrap();
    let corrected = DateTime::new(2026, 5, 10, 5, 0, 1).unwrap();

    assert_eq!(alarm.check(original), Some(AlarmDecision::Fire));
    assert_eq!(alarm.check(corrected), Some(AlarmDecision::Idle));
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run:

```bash
cargo test
```

Expected: FAIL with missing `DailyAlarm` and `AlarmDecision`.

- [ ] **Step 3: Implement `DailyAlarm` and `AlarmDecision`**

Add this code above the `#[cfg(test)] mod tests` block in `src/clock.rs`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlarmDecision {
    Idle,
    Fire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DailyAlarm {
    alarm_time: Time,
    utc_offset_minutes: i16,
    last_fired_local_day: Option<Date>,
}

impl DailyAlarm {
    pub fn new(hour: u8, minute: u8, utc_offset_minutes: i16) -> Option<Self> {
        Some(Self {
            alarm_time: Time::new(hour, minute, 0)?,
            utc_offset_minutes,
            last_fired_local_day: None,
        })
    }

    pub fn check(&mut self, utc_now: DateTime) -> Option<AlarmDecision> {
        let local_now = utc_now.to_fixed_offset(self.utc_offset_minutes)?;

        if local_now.time < self.alarm_time {
            return Some(AlarmDecision::Idle);
        }

        if self.last_fired_local_day == Some(local_now.date) {
            return Some(AlarmDecision::Idle);
        }

        self.last_fired_local_day = Some(local_now.date);
        Some(AlarmDecision::Fire)
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run:

```bash
cargo test
```

Expected: PASS, 10 tests passed.

- [ ] **Step 5: Commit**

```bash
git add src/clock.rs
git commit -m "Add daily alarm firing guard"
```

---

### Task 3: Add Next RTC Alarm UTC Calculation

**Files:**
- Modify: `src/clock.rs`

- [ ] **Step 1: Add failing scheduler calculation tests**

Append these tests inside the existing `#[cfg(test)] mod tests` in `src/clock.rs`:

```rust
#[test]
fn next_alarm_utc_returns_today_when_before_local_alarm() {
    let utc_now = DateTime::new(2026, 5, 10, 4, 30, 0).unwrap();

    let next = next_alarm_utc(utc_now, 6, 0, 60).unwrap();

    assert_eq!(next, DateTime::new(2026, 5, 10, 5, 0, 0).unwrap());
}

#[test]
fn next_alarm_utc_returns_tomorrow_when_at_local_alarm() {
    let utc_now = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();

    let next = next_alarm_utc(utc_now, 6, 0, 60).unwrap();

    assert_eq!(next, DateTime::new(2026, 5, 11, 5, 0, 0).unwrap());
}

#[test]
fn next_alarm_utc_returns_tomorrow_when_after_local_alarm() {
    let utc_now = DateTime::new(2026, 5, 10, 5, 1, 0).unwrap();

    let next = next_alarm_utc(utc_now, 6, 0, 60).unwrap();

    assert_eq!(next, DateTime::new(2026, 5, 11, 5, 0, 0).unwrap());
}

#[test]
fn next_alarm_utc_handles_positive_offset_across_utc_midnight() {
    let utc_now = DateTime::new(2026, 5, 10, 22, 30, 0).unwrap();

    let next = next_alarm_utc(utc_now, 0, 30, 120).unwrap();

    assert_eq!(next, DateTime::new(2026, 5, 11, 22, 30, 0).unwrap());
}

#[test]
fn next_alarm_utc_handles_negative_offset_across_utc_midnight() {
    let utc_now = DateTime::new(2026, 5, 10, 1, 0, 0).unwrap();

    let next = next_alarm_utc(utc_now, 23, 30, -120).unwrap();

    assert_eq!(next, DateTime::new(2026, 5, 10, 1, 30, 0).unwrap());
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run:

```bash
cargo test
```

Expected: FAIL with missing `next_alarm_utc`.

- [ ] **Step 3: Implement `next_alarm_utc`**

Add these methods and function above the `#[cfg(test)] mod tests` block in `src/clock.rs`:

```rust
impl DateTime {
    pub fn from_fixed_offset(local: Self, offset_minutes: i16) -> Option<Self> {
        local.to_fixed_offset(-offset_minutes)
    }
}

pub fn next_alarm_utc(
    utc_now: DateTime,
    alarm_hour: u8,
    alarm_minute: u8,
    utc_offset_minutes: i16,
) -> Option<DateTime> {
    let alarm_time = Time::new(alarm_hour, alarm_minute, 0)?;
    let local_now = utc_now.to_fixed_offset(utc_offset_minutes)?;

    let alarm_date = if local_now.time < alarm_time {
        local_now.date
    } else {
        local_now.date.add_days(1)?
    };

    let local_alarm = DateTime {
        date: alarm_date,
        time: alarm_time,
    };

    DateTime::from_fixed_offset(local_alarm, utc_offset_minutes)
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run:

```bash
cargo test
```

Expected: PASS, 15 tests passed.

- [ ] **Step 5: Commit**

```bash
git add src/clock.rs
git commit -m "Add next RTC alarm calculation"
```

---

### Task 4: Add Clock Trait and Host Fake

**Files:**
- Modify: `src/clock.rs`

- [ ] **Step 1: Add failing clock trait tests**

Append these tests inside the existing `#[cfg(test)] mod tests` in `src/clock.rs`:

```rust
#[test]
fn fake_clock_returns_no_time_before_initialization() {
    let clock = FakeClock::new();

    assert_eq!(clock.now_utc(), None);
}

#[test]
fn fake_clock_can_be_set_and_read_back() {
    let mut clock = FakeClock::new();
    let utc = DateTime::new(2026, 5, 10, 5, 0, 0).unwrap();

    clock.set_utc(utc);

    assert_eq!(clock.now_utc(), Some(utc));
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run:

```bash
cargo test
```

Expected: FAIL with missing `Clock` and `FakeClock`.

- [ ] **Step 3: Implement `Clock` and test-only `FakeClock`**

Add this code above the `#[cfg(test)] mod tests` block in `src/clock.rs`:

```rust
pub trait Clock {
    fn now_utc(&self) -> Option<DateTime>;
    fn set_utc(&mut self, utc: DateTime);
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
struct FakeClock {
    now: Option<DateTime>,
}

#[cfg(test)]
impl FakeClock {
    fn new() -> Self {
        Self { now: None }
    }
}

#[cfg(test)]
impl Clock for FakeClock {
    fn now_utc(&self) -> Option<DateTime> {
        self.now
    }

    fn set_utc(&mut self, utc: DateTime) {
        self.now = Some(utc);
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run:

```bash
cargo test
```

Expected: PASS, 17 tests passed.

- [ ] **Step 5: Commit**

```bash
git add src/clock.rs
git commit -m "Add clock abstraction"
```

---

### Task 5: Add Formatting and Full Verification

**Files:**
- Modify: `src/clock.rs` only if `cargo fmt` changes formatting.

- [ ] **Step 1: Format code**

Run:

```bash
cargo fmt
```

Expected: no errors.

- [ ] **Step 2: Run full tests**

Run:

```bash
cargo test
```

Expected: PASS, 17 tests passed.

- [ ] **Step 3: Run clippy if installed**

Run:

```bash
cargo clippy --all-targets -- -D warnings
```

Expected: PASS with no warnings. If the `clippy` component is not installed, record that and do not change code to work around a missing local tool.

- [ ] **Step 4: Commit verification formatting if needed**

If `cargo fmt` changed files:

```bash
git add src/clock.rs
git commit -m "Format clock alarm core"
```

If `cargo fmt` did not change files, do not create an empty commit.

---

## Completion Criteria

- `src/clock.rs` contains all host-testable clock/alarm core logic.
- `DailyAlarm::check` fires once per fixed-offset local day at or after the configured alarm time.
- `next_alarm_utc` calculates the next UTC date/time to program into the RP2040 RTC alarm.
- `Clock` trait exists for later RP2040 RTC integration.
- `cargo test` passes on the host.
- No embedded HAL, Wi-Fi, PWM, or RTC interrupt code is added in this slice.
