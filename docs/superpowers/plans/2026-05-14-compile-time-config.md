# Compile-Time Config Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move firmware settings out of `main.rs` into typed compile-time configuration.

**Architecture:** Add a small `config` module with grouped structs and one `CONFIG` constant. `main.rs` consumes alarm and RTC settings from `CONFIG`; servo, Wi-Fi, and NTP settings remain inert placeholders for later slices.

**Tech Stack:** Rust 2024, no_std library, Embassy RP firmware, host unit tests with `cargo test`.

---

## File Structure

- Create `src/config.rs`: typed config structs, `CONFIG`, `RtcConfig::status_log_interval_secs`, and host tests.
- Modify `src/lib.rs`: export `config` to host and firmware builds.
- Modify `src/main.rs`: replace hardcoded alarm and RTC status constants with `CONFIG`.

## Task 1: Add Compile-Time Config Module

**Files:**

- Create: `src/config.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Write failing config tests**

Create `src/config.rs` with structs, `CONFIG`, and tests in one pass so compile errors identify missing exports and invalid API wiring:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FirmwareConfig {
    pub alarm: AlarmConfig,
    pub rtc: RtcConfig,
    pub servo: ServoConfig,
    pub wifi: WifiConfig,
    pub ntp: NtpConfig,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AlarmConfig {
    pub hour: u8,
    pub minute: u8,
    pub utc_offset_minutes: i16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RtcConfig {
    pub debug_status_log_interval_secs: u64,
    pub release_status_log_interval_secs: u64,
}

impl RtcConfig {
    pub const fn status_log_interval_secs(&self) -> u64 {
        if cfg!(debug_assertions) {
            self.debug_status_log_interval_secs
        } else {
            self.release_status_log_interval_secs
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServoConfig {
    pub gpio_pin: u8,
    pub neutral_pulse_us: u16,
    pub target_pulse_us: u16,
    pub movement_duration_ms: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WifiConfig {
    pub credentials_source: CredentialsSource,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CredentialsSource {
    NotConfigured,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NtpConfig {
    pub server: &'static str,
    pub sync_interval_secs: u64,
}

pub const CONFIG: FirmwareConfig = FirmwareConfig {
    alarm: AlarmConfig {
        hour: 6,
        minute: 0,
        utc_offset_minutes: 0,
    },
    rtc: RtcConfig {
        debug_status_log_interval_secs: 1,
        release_status_log_interval_secs: 30,
    },
    servo: ServoConfig {
        gpio_pin: 16,
        neutral_pulse_us: 1500,
        target_pulse_us: 2000,
        movement_duration_ms: 1000,
    },
    wifi: WifiConfig {
        credentials_source: CredentialsSource::NotConfigured,
    },
    ntp: NtpConfig {
        server: "pool.ntp.org",
        sync_interval_secs: 30 * 60,
    },
};

#[cfg(test)]
mod tests {
    use super::{CredentialsSource, CONFIG};

    #[test]
    fn alarm_config_is_valid() {
        assert!(CONFIG.alarm.hour < 24);
        assert!(CONFIG.alarm.minute < 60);
    }

    #[test]
    fn rtc_status_intervals_are_nonzero() {
        assert!(CONFIG.rtc.debug_status_log_interval_secs > 0);
        assert!(CONFIG.rtc.release_status_log_interval_secs > 0);
        assert!(CONFIG.rtc.status_log_interval_secs() > 0);
    }

    #[test]
    fn servo_config_is_valid() {
        assert!(CONFIG.servo.neutral_pulse_us > 0);
        assert!(CONFIG.servo.target_pulse_us > 0);
        assert!(CONFIG.servo.movement_duration_ms > 0);
    }

    #[test]
    fn wifi_credentials_are_explicitly_unconfigured() {
        assert_eq!(
            CONFIG.wifi.credentials_source,
            CredentialsSource::NotConfigured
        );
    }

    #[test]
    fn ntp_config_is_valid() {
        assert!(!CONFIG.ntp.server.is_empty());
        assert!(CONFIG.ntp.sync_interval_secs > 0);
    }
}
```

- [ ] **Step 2: Export module from library**

Modify `src/lib.rs` to include `config`:

```rust
#![cfg_attr(not(test), no_std)]

pub mod alarm;
pub mod clock;
pub mod config;

#[cfg(target_arch = "arm")]
pub mod rtc_alarm;

#[cfg(target_arch = "arm")]
pub mod rtc_clock;
```

- [ ] **Step 3: Run tests**

Run:

```bash
cargo test
```

Expected: PASS, 27 tests total. Existing 22 tests plus 5 config tests.

- [ ] **Step 4: Commit config module**

Run:

```bash
git add src/config.rs src/lib.rs
git commit -m "Add compile-time firmware config"
```

## Task 2: Wire Firmware Entrypoint To Config

**Files:**

- Modify: `src/main.rs`

- [ ] **Step 1: Update imports and remove constants**

In `src/main.rs`, add config import:

```rust
#[cfg(target_arch = "arm")]
use blinds::config::CONFIG;
```

Remove these constants:

```rust
#[cfg(target_arch = "arm")]
const STATUS_LOG_INTERVAL_SECS: u64 = if cfg!(debug_assertions) { 1 } else { 30 };
#[cfg(target_arch = "arm")]
const ALARM_HOUR: u8 = 6;
#[cfg(target_arch = "arm")]
const ALARM_MINUTE: u8 = 0;
#[cfg(target_arch = "arm")]
const UTC_OFFSET_MINUTES: i16 = 0;
```

- [ ] **Step 2: Replace alarm construction**

Change:

```rust
let mut alarm = DailyAlarm::new(ALARM_HOUR, ALARM_MINUTE, UTC_OFFSET_MINUTES).unwrap();
```

To:

```rust
let mut alarm = DailyAlarm::new(
    CONFIG.alarm.hour,
    CONFIG.alarm.minute,
    CONFIG.alarm.utc_offset_minutes,
)
.unwrap();
```

- [ ] **Step 3: Replace next alarm calculation**

Change:

```rust
next_alarm_utc(now, ALARM_HOUR, ALARM_MINUTE, UTC_OFFSET_MINUTES)
```

To:

```rust
next_alarm_utc(
    now,
    CONFIG.alarm.hour,
    CONFIG.alarm.minute,
    CONFIG.alarm.utc_offset_minutes,
)
```

Apply this replacement in both places in `src/main.rs`.

- [ ] **Step 4: Replace status log interval**

Change:

```rust
Duration::from_secs(STATUS_LOG_INTERVAL_SECS)
```

To:

```rust
Duration::from_secs(CONFIG.rtc.status_log_interval_secs())
```

- [ ] **Step 5: Replace alarm event handling arguments**

Change:

```rust
handle_alarm_event(
    &mut alarm,
    now,
    ALARM_HOUR,
    ALARM_MINUTE,
    UTC_OFFSET_MINUTES,
)
```

To:

```rust
handle_alarm_event(
    &mut alarm,
    now,
    CONFIG.alarm.hour,
    CONFIG.alarm.minute,
    CONFIG.alarm.utc_offset_minutes,
)
```

- [ ] **Step 6: Run host and embedded checks**

Run:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --target thumbv6m-none-eabi
```

Expected:

- `cargo fmt --check`: PASS
- `cargo test`: PASS, 27 tests total
- `cargo clippy --all-targets -- -D warnings`: PASS
- `cargo build --target thumbv6m-none-eabi`: PASS

- [ ] **Step 7: Commit firmware wiring**

Run:

```bash
git add src/main.rs
git commit -m "Use firmware config in main"
```

## Task 3: Final Verification

**Files:**

- No expected file changes.

- [ ] **Step 1: Check git status**

Run:

```bash
git status --short
```

Expected: no output.

- [ ] **Step 2: Run final verification**

Run:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --target thumbv6m-none-eabi
```

Expected:

- `cargo fmt --check`: PASS
- `cargo test`: PASS, 27 tests total
- `cargo clippy --all-targets -- -D warnings`: PASS
- `cargo build --target thumbv6m-none-eabi`: PASS

Hardware run is optional for this slice. If run, use:

```bash
cargo run --target thumbv6m-none-eabi
```

Expected RTT key lines:

```text
rtc seeded utc=2026-5-10 5:59:50
rtc next alarm utc=2026-5-10 6:0:0
rtc alarm irq
alarm fired utc=2026-5-10 6:0:0
rtc next alarm utc=2026-5-11 6:0:0
```

## Self-Review

- Spec coverage: Task 1 adds `src/config.rs`, typed structs, placeholders, `CONFIG`, and host tests. Task 2 replaces hardcoded `main.rs` alarm and RTC status constants. Task 3 verifies unchanged behavior.
- Placeholder scan: no TBD/TODO/fill-in steps remain.
- Type consistency: plan uses `FirmwareConfig`, `AlarmConfig`, `RtcConfig`, `ServoConfig`, `WifiConfig`, `CredentialsSource`, `NtpConfig`, and `CONFIG` consistently.
