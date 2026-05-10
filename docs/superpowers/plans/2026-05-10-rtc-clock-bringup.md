# RTC Clock Bring-Up Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add an embedded-only RP2040 RTC wrapper that can set/read UTC time, compute/program the next fixed-offset alarm UTC, and log RTC status over RTT.

**Architecture:** Keep host clock logic in `src/clock.rs`. Add `src/rtc_clock.rs` compiled only for ARM targets to wrap `embassy_rp::rtc::Rtc`. Update firmware `main` to seed the RTC, schedule the next alarm using existing clock core logic, and log current RTC time at 1s in debug or 30s in release.

**Tech Stack:** Embassy RP RTC API, project `clock` module, defmt RTT logging, Rust `no_std` embedded build.

---

## File Structure

- Modify `src/lib.rs`: export `rtc_clock` only on ARM targets.
- Create `src/rtc_clock.rs`: embedded RTC wrapper, conversions, alarm scheduling.
- Modify `src/main.rs`: RTC bring-up flow and interval logging.

---

### Task 1: Add Embedded RTC Wrapper

**Files:**
- Modify: `src/lib.rs`
- Create: `src/rtc_clock.rs`

- [ ] **Step 1: Export embedded-only module**

Update `src/lib.rs`:

```rust
#![cfg_attr(not(test), no_std)]

pub mod clock;

#[cfg(target_arch = "arm")]
pub mod rtc_clock;
```

- [ ] **Step 2: Create RTC wrapper**

Create `src/rtc_clock.rs`:

```rust
use crate::clock::{Clock, DateTime as AppDateTime};
use embassy_rp::peripherals::RTC;
use embassy_rp::rtc::{
    DateTime as EmbassyDateTime, DateTimeFilter, DayOfWeek, Rtc, RtcError,
};

pub struct RtcClock<'d> {
    rtc: Rtc<'d, RTC>,
}

impl<'d> RtcClock<'d> {
    pub fn new(rtc: RTC) -> Self {
        Self { rtc: Rtc::new(rtc) }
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
        if let Ok(dt) = to_embassy_datetime(utc) {
            let _ = self.rtc.set_datetime(dt);
        }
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
```

`DayOfWeek::Sunday` is acceptable for this bring-up because the scheduled alarm filter does not match on day of week. Later timezone/calendar work can compute it correctly.

- [ ] **Step 3: Build embedded target**

Run:

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: PASS.

- [ ] **Step 4: Run host tests**

Run:

```bash
cargo test
```

Expected: PASS, 19 tests.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/rtc_clock.rs
git commit -m "Add RP2040 RTC clock wrapper"
```

---

### Task 2: Wire RTC Bring-Up into Firmware

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Replace firmware heartbeat with RTC bring-up**

Replace ARM-only imports and firmware main in `src/main.rs` with:

```rust
#[cfg(target_arch = "arm")]
use blinds::clock::{next_alarm_utc, Clock, DateTime};
#[cfg(target_arch = "arm")]
use blinds::rtc_clock::RtcClock;
#[cfg(target_arch = "arm")]
use defmt::{error, info};
#[cfg(target_arch = "arm")]
use defmt_rtt as _;
#[cfg(target_arch = "arm")]
use embassy_executor::Spawner;
#[cfg(target_arch = "arm")]
use embassy_time::{Duration, Timer};
#[cfg(target_arch = "arm")]
use panic_probe as _;

#[cfg(target_arch = "arm")]
const STATUS_LOG_INTERVAL_SECS: u64 = if cfg!(debug_assertions) { 1 } else { 30 };
#[cfg(target_arch = "arm")]
const ALARM_HOUR: u8 = 6;
#[cfg(target_arch = "arm")]
const ALARM_MINUTE: u8 = 0;
#[cfg(target_arch = "arm")]
const BRINGUP_UTC_OFFSET_MINUTES: i16 = 0;

#[cfg(target_arch = "arm")]
#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let peripherals = embassy_rp::init(Default::default());
    let mut rtc = RtcClock::new(peripherals.RTC);

    info!("blinds firmware boot");

    let seed = DateTime::new(2026, 5, 10, 5, 59, 50).unwrap();
    rtc.set_utc(seed);
    info!(
        "rtc seeded utc {}-{}-{} {}:{}:{}",
        seed.date.year, seed.date.month, seed.date.day, seed.time.hour, seed.time.minute, seed.time.second
    );

    if let Some(now) = rtc.now_utc() {
        if let Some(next_alarm) = next_alarm_utc(
            now,
            ALARM_HOUR,
            ALARM_MINUTE,
            BRINGUP_UTC_OFFSET_MINUTES,
        ) {
            match rtc.schedule_alarm_utc(next_alarm) {
                Ok(()) => info!(
                    "next alarm utc {}-{}-{} {}:{}:{}",
                    next_alarm.date.year,
                    next_alarm.date.month,
                    next_alarm.date.day,
                    next_alarm.time.hour,
                    next_alarm.time.minute,
                    next_alarm.time.second
                ),
                Err(_) => error!("failed to schedule rtc alarm"),
            }
        } else {
            error!("failed to compute next alarm utc");
        }
    } else {
        error!("rtc time unavailable after seed");
    }

    loop {
        if let Some(now) = rtc.now_utc() {
            info!(
                "rtc now utc {}-{}-{} {}:{}:{}",
                now.date.year, now.date.month, now.date.day, now.time.hour, now.time.minute, now.time.second
            );
        } else {
            error!("rtc now unavailable");
        }

        Timer::after(Duration::from_secs(STATUS_LOG_INTERVAL_SECS)).await;
    }
}
```

Keep the existing top-level `#![cfg_attr(...)]` attributes and non-ARM `fn main() {}` stub.

- [ ] **Step 2: Build embedded target**

Run:

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: PASS.

- [ ] **Step 3: Run host tests**

Run:

```bash
cargo test
```

Expected: PASS, 19 tests.

- [ ] **Step 4: Commit**

```bash
git add src/main.rs
git commit -m "Log RTC clock bringup status"
```

---

### Task 3: Run Firmware and Verify Logs

**Files:**
- No source files expected.

- [ ] **Step 1: Run firmware**

Run:

```bash
cargo run --target thumbv6m-none-eabi
```

Expected debug RTT output includes:

```text
blinds firmware boot
rtc seeded utc 2026-5-10 5:59:50
next alarm utc 2026-5-10 6:0:0
rtc now utc ...
```

`rtc now utc` repeats approximately once per second in debug builds.

- [ ] **Step 2: If cargo runner fails, run explicit probe-rs**

Run:

```bash
probe-rs run --chip RP2040 --protocol swd --speed 1000 --rtt-scan-memory target/thumbv6m-none-eabi/debug/blinds
```

Expected output is the same as Step 1.

- [ ] **Step 3: Commit only if files changed**

If no files changed, do not commit.

---

### Task 4: Final Verification

**Files:**
- No source files expected.

- [ ] **Step 1: Run formatting**

```bash
cargo fmt --check
```

Expected: PASS.

- [ ] **Step 2: Run host tests**

```bash
cargo test
```

Expected: PASS, 19 tests.

- [ ] **Step 3: Run embedded build**

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: PASS.

- [ ] **Step 4: Run host clippy**

```bash
cargo clippy --all-targets -- -D warnings
```

Expected: PASS.

- [ ] **Step 5: Check status**

```bash
git status --short
```

Expected: no output.

---

## Completion Criteria

- RTC wrapper builds only for ARM embedded target.
- Host tests remain plain `cargo test`.
- Firmware logs seeded UTC time, computed next alarm UTC, and current RTC UTC.
- Debug firmware logs RTC status every 1 second.
- Release firmware uses a 30 second RTC status interval.
- Hardware RTC alarm is scheduled for the computed UTC date/time.
- No RTC IRQ, Wi-Fi, NTP, servo, or persistent storage code is added.
