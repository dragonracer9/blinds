# Periodic NTP And DST Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add multiple NTP server fallback, periodic step-based NTP resync, and Europe/Berlin DST-aware daily alarm scheduling.

**Architecture:** Keep RTC storage and hardware alarms in UTC. Add a host-testable timezone module for Europe/Berlin civil-time conversion, update alarm logic to use a local-time policy, and keep all RTC writes in `main.rs`. Extend the ARM NTP client with fallback and let `wifi.rs` run a periodic sync loop that signals UTC samples to `main.rs`.

**Tech Stack:** Rust 2024, no-std-compatible host-tested modules, Embassy RP2040, CYW43/embassy-net, defmt, host `cargo test`, ARM `cargo build`.

---

## File Map

- Create `src/timezone.rs`: local-time policy, Europe/Berlin DST rules, conversion helpers, policy-aware next-alarm calculation, host tests.
- Modify `src/lib.rs`: export `timezone`.
- Modify `src/config.rs`: replace fixed alarm UTC offset with `LocalTimePolicy`; add NTP server list and retry interval.
- Modify `src/clock.rs`: update `DailyAlarm` to use `LocalTimePolicy`.
- Modify `src/alarm.rs`: update `handle_alarm_event(...)` to use policy-aware next alarm.
- Modify `src/ntp.rs`: add `NoServers`; add ARM fallback helper over multiple servers.
- Modify `src/wifi.rs`: run periodic NTP sync with success interval and failure retry interval.
- Modify `src/main.rs`: use policy-aware alarm construction and scheduling.
- Modify `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`: update limitations after implementation.

## Task 1: Add Europe/Berlin Timezone Helpers

**Files:**
- Create: `src/timezone.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Export the module**

Add this to `src/lib.rs`:

```rust
pub mod timezone;
```

- [ ] **Step 2: Create failing timezone tests**

Create `src/timezone.rs` with the API shape and tests below. The temporary implementations intentionally return `None` or a fixed offset so the DST tests fail first.

```rust
use crate::clock::{Date, DateTime};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(target_arch = "arm", derive(defmt::Format))]
pub enum LocalTimePolicy {
    FixedOffset { minutes: i16 },
    EuropeBerlin,
}

pub fn local_from_utc(utc: DateTime, policy: LocalTimePolicy) -> Option<DateTime> {
    match policy {
        LocalTimePolicy::FixedOffset { minutes } => utc.to_fixed_offset(minutes),
        LocalTimePolicy::EuropeBerlin => utc.to_fixed_offset(60),
    }
}

pub fn utc_from_local(local: DateTime, policy: LocalTimePolicy) -> Option<DateTime> {
    match policy {
        LocalTimePolicy::FixedOffset { minutes } => DateTime::from_fixed_offset(local, minutes),
        LocalTimePolicy::EuropeBerlin => DateTime::from_fixed_offset(local, 60),
    }
}

pub fn next_alarm_utc_for_policy(
    _utc_now: DateTime,
    _alarm_hour: u8,
    _alarm_minute: u8,
    _policy: LocalTimePolicy,
) -> Option<DateTime> {
    None
}

fn berlin_offset_minutes(_utc: DateTime) -> Option<i16> {
    Some(60)
}

fn last_sunday(year: u16, month: u8) -> Option<Date> {
    let _ = (year, month);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> DateTime {
        DateTime::new(year, month, day, hour, minute, second).unwrap()
    }

    #[test]
    fn finds_last_sunday_in_march_2026() {
        assert_eq!(last_sunday(2026, 3), Some(Date::new(2026, 3, 29).unwrap()));
    }

    #[test]
    fn finds_last_sunday_in_october_2026() {
        assert_eq!(last_sunday(2026, 10), Some(Date::new(2026, 10, 25).unwrap()));
    }

    #[test]
    fn berlin_offset_is_standard_before_march_transition() {
        assert_eq!(berlin_offset_minutes(dt(2026, 3, 29, 0, 59, 59)), Some(60));
    }

    #[test]
    fn berlin_offset_is_dst_at_march_transition() {
        assert_eq!(berlin_offset_minutes(dt(2026, 3, 29, 1, 0, 0)), Some(120));
    }

    #[test]
    fn berlin_offset_is_dst_before_october_transition() {
        assert_eq!(berlin_offset_minutes(dt(2026, 10, 25, 0, 59, 59)), Some(120));
    }

    #[test]
    fn berlin_offset_is_standard_at_october_transition() {
        assert_eq!(berlin_offset_minutes(dt(2026, 10, 25, 1, 0, 0)), Some(60));
    }

    #[test]
    fn converts_summer_berlin_local_alarm_to_utc() {
        assert_eq!(
            utc_from_local(dt(2026, 7, 1, 6, 0, 0), LocalTimePolicy::EuropeBerlin),
            Some(dt(2026, 7, 1, 4, 0, 0))
        );
    }

    #[test]
    fn converts_winter_berlin_local_alarm_to_utc() {
        assert_eq!(
            utc_from_local(dt(2026, 1, 1, 6, 0, 0), LocalTimePolicy::EuropeBerlin),
            Some(dt(2026, 1, 1, 5, 0, 0))
        );
    }

    #[test]
    fn next_berlin_alarm_before_summer_alarm_is_same_local_day() {
        assert_eq!(
            next_alarm_utc_for_policy(
                dt(2026, 7, 1, 3, 59, 0),
                6,
                0,
                LocalTimePolicy::EuropeBerlin
            ),
            Some(dt(2026, 7, 1, 4, 0, 0))
        );
    }

    #[test]
    fn next_berlin_alarm_after_summer_alarm_is_next_local_day() {
        assert_eq!(
            next_alarm_utc_for_policy(
                dt(2026, 7, 1, 4, 0, 0),
                6,
                0,
                LocalTimePolicy::EuropeBerlin
            ),
            Some(dt(2026, 7, 2, 4, 0, 0))
        );
    }
}
```

- [ ] **Step 3: Run the targeted tests and verify failure**

Run:

```bash
cargo test timezone
```

Expected: tests compile and at least the DST/next-alarm tests fail.

- [ ] **Step 4: Implement timezone helpers**

Replace `src/timezone.rs` with:

```rust
use crate::clock::{Date, DateTime, Time};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(target_arch = "arm", derive(defmt::Format))]
pub enum LocalTimePolicy {
    FixedOffset { minutes: i16 },
    EuropeBerlin,
}

pub fn local_from_utc(utc: DateTime, policy: LocalTimePolicy) -> Option<DateTime> {
    let offset = match policy {
        LocalTimePolicy::FixedOffset { minutes } => minutes,
        LocalTimePolicy::EuropeBerlin => berlin_offset_minutes(utc)?,
    };
    utc.to_fixed_offset(offset)
}

pub fn utc_from_local(local: DateTime, policy: LocalTimePolicy) -> Option<DateTime> {
    match policy {
        LocalTimePolicy::FixedOffset { minutes } => DateTime::from_fixed_offset(local, minutes),
        LocalTimePolicy::EuropeBerlin => utc_from_berlin_local(local),
    }
}

pub fn next_alarm_utc_for_policy(
    utc_now: DateTime,
    alarm_hour: u8,
    alarm_minute: u8,
    policy: LocalTimePolicy,
) -> Option<DateTime> {
    let alarm_time = Time::new(alarm_hour, alarm_minute, 0)?;
    let local_now = local_from_utc(utc_now, policy)?;

    let alarm_date = if local_now.time < alarm_time {
        local_now.date
    } else {
        local_now.date.add_days(1)?
    };

    utc_from_local(
        DateTime {
            date: alarm_date,
            time: alarm_time,
        },
        policy,
    )
}

fn utc_from_berlin_local(local: DateTime) -> Option<DateTime> {
    let summer_candidate = DateTime::from_fixed_offset(local, 120)?;
    if local_from_utc(summer_candidate, LocalTimePolicy::EuropeBerlin) == Some(local) {
        return Some(summer_candidate);
    }

    let winter_candidate = DateTime::from_fixed_offset(local, 60)?;
    if local_from_utc(winter_candidate, LocalTimePolicy::EuropeBerlin) == Some(local) {
        return Some(winter_candidate);
    }

    None
}

fn berlin_offset_minutes(utc: DateTime) -> Option<i16> {
    let start = DateTime {
        date: last_sunday(utc.date.year, 3)?,
        time: Time::new(1, 0, 0)?,
    };
    let end = DateTime {
        date: last_sunday(utc.date.year, 10)?,
        time: Time::new(1, 0, 0)?,
    };

    if utc >= start && utc < end {
        Some(120)
    } else {
        Some(60)
    }
}

fn last_sunday(year: u16, month: u8) -> Option<Date> {
    let mut day = 31;
    while Date::new(year, month, day).is_none() {
        day -= 1;
    }

    loop {
        let date = Date::new(year, month, day)?;
        if day_of_week(date)? == 0 {
            return Some(date);
        }
        day -= 1;
    }
}

fn day_of_week(date: Date) -> Option<u8> {
    let mut month = i32::from(date.month);
    let mut year = i32::from(date.year);
    if month < 3 {
        month += 12;
        year -= 1;
    }

    let q = i32::from(date.day);
    let k = year % 100;
    let j = year / 100;
    let h = (q + ((13 * (month + 1)) / 5) + k + (k / 4) + (j / 4) + (5 * j)).rem_euclid(7);
    Some(((h + 6) % 7) as u8)
}
```

Keep the tests from Step 2 in the same file below the implementation.

- [ ] **Step 5: Run the targeted tests and verify pass**

Run:

```bash
cargo test timezone
```

Expected: all timezone tests pass.

- [ ] **Step 6: Commit Task 1**

Run:

```bash
git add src/lib.rs src/timezone.rs
git commit -m "Add Berlin timezone alarm helpers"
```

## Task 2: Move Alarm Logic To LocalTimePolicy

**Files:**
- Modify: `src/config.rs`
- Modify: `src/clock.rs`
- Modify: `src/alarm.rs`

- [ ] **Step 1: Update config types**

In `src/config.rs`, import the policy:

```rust
use crate::timezone::LocalTimePolicy;
```

Change `AlarmConfig` to:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AlarmConfig {
    pub hour: u8,
    pub minute: u8,
    pub local_time_policy: LocalTimePolicy,
}
```

Change `CONFIG.alarm` to:

```rust
alarm: AlarmConfig {
    hour: 6,
    minute: 0,
    local_time_policy: LocalTimePolicy::EuropeBerlin,
},
```

Keep the existing alarm config validity test, but add:

```rust
assert_eq!(
    config.alarm.local_time_policy,
    LocalTimePolicy::EuropeBerlin
);
```

- [ ] **Step 2: Update DailyAlarm**

In `src/clock.rs`, import:

```rust
use crate::timezone::{LocalTimePolicy, local_from_utc};
```

Change `DailyAlarm` to store:

```rust
local_time_policy: LocalTimePolicy,
```

Change constructors to:

```rust
pub fn new(hour: u8, minute: u8, local_time_policy: LocalTimePolicy) -> Option<Self> {
    Self::new_with_last_fired(hour, minute, local_time_policy, None)
}

pub fn new_with_last_fired(
    hour: u8,
    minute: u8,
    local_time_policy: LocalTimePolicy,
    last_fired_local_day: Option<Date>,
) -> Option<Self> {
    Some(Self {
        alarm_time: Time::new(hour, minute, 0)?,
        local_time_policy,
        last_fired_local_day,
    })
}
```

Change `check(...)` to use:

```rust
let local_now = local_from_utc(utc_now, self.local_time_policy)?;
```

Keep the existing `next_alarm_utc(...)` function for fixed-offset callers and tests.

- [ ] **Step 3: Update alarm event handling**

In `src/alarm.rs`, import `LocalTimePolicy` and `next_alarm_utc_for_policy`:

```rust
use crate::timezone::{LocalTimePolicy, next_alarm_utc_for_policy};
```

Change `handle_alarm_event(...)` to:

```rust
pub fn handle_alarm_event(
    alarm: &mut DailyAlarm,
    utc_now: DateTime,
    alarm_hour: u8,
    alarm_minute: u8,
    local_time_policy: LocalTimePolicy,
) -> Option<AlarmEvent> {
    let next_alarm_utc =
        next_alarm_utc_for_policy(utc_now, alarm_hour, alarm_minute, local_time_policy)?;

    Some(AlarmEvent {
        decision: alarm.check(utc_now)?,
        next_alarm_utc,
    })
}
```

This order is intentional: next-alarm calculation must succeed before `alarm.check(...)` can mutate `last_fired_local_day`.

- [ ] **Step 4: Update tests to use explicit policies**

In existing `src/clock.rs` and `src/alarm.rs` tests, replace `DailyAlarm::new(6, 0, 0)` with:

```rust
DailyAlarm::new(6, 0, LocalTimePolicy::FixedOffset { minutes: 0 })
```

Replace `DailyAlarm::new_with_last_fired(..., 0, ...)` with:

```rust
DailyAlarm::new_with_last_fired(
    6,
    0,
    LocalTimePolicy::FixedOffset { minutes: 0 },
    last_fired,
)
```

Replace `handle_alarm_event(..., 6, 0, 0)` with:

```rust
handle_alarm_event(
    &mut alarm,
    now,
    6,
    0,
    LocalTimePolicy::FixedOffset { minutes: 0 },
)
```

Update the affected test modules to import `LocalTimePolicy`, for example:

```rust
use crate::timezone::LocalTimePolicy;
```

- [ ] **Step 5: Add Berlin alarm guard tests**

Add tests showing Berlin local-day guard behavior:

```rust
#[test]
fn daily_alarm_uses_berlin_local_day_in_summer() {
    let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::EuropeBerlin).unwrap();

    assert_eq!(
        alarm.check(DateTime::new(2026, 7, 1, 3, 59, 59).unwrap()),
        Some(AlarmDecision::Idle)
    );
    assert_eq!(
        alarm.check(DateTime::new(2026, 7, 1, 4, 0, 0).unwrap()),
        Some(AlarmDecision::Fire)
    );
    assert_eq!(
        alarm.check(DateTime::new(2026, 7, 1, 5, 0, 0).unwrap()),
        Some(AlarmDecision::Idle)
    );
}

#[test]
fn daily_alarm_uses_berlin_local_day_in_winter() {
    let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::EuropeBerlin).unwrap();

    assert_eq!(
        alarm.check(DateTime::new(2026, 1, 1, 4, 59, 59).unwrap()),
        Some(AlarmDecision::Idle)
    );
    assert_eq!(
        alarm.check(DateTime::new(2026, 1, 1, 5, 0, 0).unwrap()),
        Some(AlarmDecision::Fire)
    );
}
```

- [ ] **Step 6: Run host tests**

Run:

```bash
cargo test clock
cargo test alarm
cargo test timezone
cargo test config
```

Expected: all selected tests pass.

- [ ] **Step 7: Do not commit yet**

Do not commit this task by itself. `src/config.rs` has changed shape, but ARM `src/main.rs` still needs to be updated in Task 3. Commit Task 2 and Task 3 together after ARM-relevant code is buildable again.

## Task 3: Use Policy-Aware Scheduling In Firmware Main

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Update imports**

Replace the `next_alarm_utc` import in `src/main.rs` with:

```rust
use blinds::timezone::next_alarm_utc_for_policy;
```

- [ ] **Step 2: Update DailyAlarm construction**

Change:

```rust
let mut alarm = DailyAlarm::new(
    CONFIG.alarm.hour,
    CONFIG.alarm.minute,
    CONFIG.alarm.utc_offset_minutes,
)
.unwrap();
```

to:

```rust
let mut alarm = DailyAlarm::new(
    CONFIG.alarm.hour,
    CONFIG.alarm.minute,
    CONFIG.alarm.local_time_policy,
)
.unwrap();
```

- [ ] **Step 3: Update next alarm calculations**

Replace every `next_alarm_utc(now_or_utc, CONFIG.alarm.hour, CONFIG.alarm.minute, CONFIG.alarm.utc_offset_minutes)` call with:

```rust
next_alarm_utc_for_policy(
    now_or_utc,
    CONFIG.alarm.hour,
    CONFIG.alarm.minute,
    CONFIG.alarm.local_time_policy,
)
```

- [ ] **Step 4: Update alarm event calls**

Replace the final argument to `handle_alarm_event(...)` from `CONFIG.alarm.utc_offset_minutes` to:

```rust
CONFIG.alarm.local_time_policy
```

- [ ] **Step 5: Check corrected NTP UTC for a crossed alarm**

In the NTP sync branch in `src/main.rs`, after pending old RTC alarm events have been processed, calculate `next_alarm` from the corrected NTP UTC sample first. If that succeeds, evaluate the alarm against the corrected NTP UTC sample before stepping the RTC:

```rust
let Some(next_alarm) = next_alarm_utc_for_policy(
    utc,
    CONFIG.alarm.hour,
    CONFIG.alarm.minute,
    CONFIG.alarm.local_time_policy,
) else {
    error!("rtc next alarm calculation failed");
    rtc_alarm::enable();
    continue;
};
```

Then run:

```rust
match alarm.check(utc) {
    Some(AlarmDecision::Fire) => {
        info!(
            "alarm fired after ntp correction utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
            utc.date.year,
            utc.date.month,
            utc.date.day,
            utc.time.hour,
            utc.time.minute,
            utc.time.second
        );
    }
    Some(AlarmDecision::Idle) => {}
    None => {
        error!("alarm check after ntp correction failed");
        rtc_alarm::enable();
        continue;
    }
}
```

This prevents a slow RTC from missing today's alarm when NTP steps time forward across the configured Berlin 06:00 alarm. Calculating `next_alarm` first is intentional: a scheduling calculation failure must not mark the local day as fired.

- [ ] **Step 6: Add a host test for the crossed-alarm behavior**

Add a host-testable helper or test around `DailyAlarm` showing this policy:

```rust
#[test]
fn forward_ntp_correction_crossing_berlin_alarm_fires_once() {
    let mut alarm = DailyAlarm::new(6, 0, LocalTimePolicy::EuropeBerlin).unwrap();

    assert_eq!(
        alarm.check(DateTime::new(2026, 7, 1, 3, 59, 0).unwrap()),
        Some(AlarmDecision::Idle)
    );
    assert_eq!(
        alarm.check(DateTime::new(2026, 7, 1, 4, 1, 0).unwrap()),
        Some(AlarmDecision::Fire)
    );
    assert_eq!(
        alarm.check(DateTime::new(2026, 7, 1, 4, 2, 0).unwrap()),
        Some(AlarmDecision::Idle)
    );
}
```

- [ ] **Step 7: Run host build/test checks**

Run:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

Expected: both pass.

- [ ] **Step 8: Run or request ARM build check**

Run this if real `.secrets/wifi.toml` exists:

```bash
cargo build --target thumbv6m-none-eabi
```

If `.secrets/wifi.toml` is absent, stop and ask the user to run the ARM build locally with real credentials and report the result. Do not create fake credentials.

- [ ] **Step 9: Commit Tasks 2 and 3 together**

Run:

```bash
git add src/config.rs src/clock.rs src/alarm.rs src/main.rs
git commit -m "Schedule RTC alarms with local time policy"
```

## Task 4: Add NTP Server Fallback Configuration

**Files:**
- Modify: `src/config.rs`
- Modify: `src/ntp.rs`

- [ ] **Step 1: Update NTP config**

Change `NtpConfig` in `src/config.rs` to:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NtpConfig {
    pub servers: &'static [&'static str],
    pub sync_interval_secs: u64,
    pub retry_interval_secs: u64,
}
```

Change `CONFIG.ntp` to:

```rust
ntp: NtpConfig {
    servers: &["pool.ntp.org", "time.google.com", "time.cloudflare.com"],
    sync_interval_secs: 24 * 60 * 60,
    retry_interval_secs: 15 * 60,
},
```

Update the config test:

```rust
#[test]
fn ntp_config_is_valid() {
    let config = config();

    assert!(!config.ntp.servers.is_empty());
    assert!(config.ntp.servers.iter().all(|server| !server.is_empty()));
    assert!(config.ntp.sync_interval_secs > 0);
    assert!(config.ntp.retry_interval_secs > 0);
}
```

- [ ] **Step 2: Add NTP errors**

In `src/ntp.rs`, add variants:

```rust
NoServers,
```

- [ ] **Step 3: Add server-list validation**

Add this host-testable helper to `src/ntp.rs`:

```rust
pub fn validate_servers(servers: &[&str]) -> Result<(), NtpError> {
    if servers.is_empty() {
        return Err(NtpError::NoServers);
    }
    if servers.iter().any(|server| server.is_empty()) {
        return Err(NtpError::Dns);
    }
    Ok(())
}
```

Add tests:

```rust
#[test]
fn validate_servers_rejects_empty_list() {
    assert_eq!(validate_servers(&[]), Err(NtpError::NoServers));
}

#[test]
fn validate_servers_rejects_empty_server_name() {
    assert_eq!(validate_servers(&["pool.ntp.org", ""]), Err(NtpError::Dns));
}

#[test]
fn validate_servers_accepts_non_empty_server_names() {
    assert_eq!(
        validate_servers(&["pool.ntp.org", "time.google.com"]),
        Ok(())
    );
}
```

- [ ] **Step 4: Run targeted tests**

Run:

```bash
cargo test ntp
cargo test config
```

Expected: all selected tests pass.

- [ ] **Step 5: Do not commit yet**

Do not commit this task by itself. `src/config.rs` now uses `CONFIG.ntp.servers`, but ARM `src/wifi.rs` still needs to be updated in Task 5. Commit Task 4 and Task 5 together after ARM-relevant code is buildable again.

## Task 5: Implement ARM NTP Fallback And Periodic Sync

**Files:**
- Modify: `src/ntp.rs`
- Modify: `src/wifi.rs`

- [ ] **Step 1: Add ARM fallback helper**

In the ARM section of `src/ntp.rs`, add:

```rust
#[cfg(target_arch = "arm")]
const NTP_SERVER_ATTEMPT_TIMEOUT: embassy_time::Duration = embassy_time::Duration::from_secs(15);

#[cfg(target_arch = "arm")]
pub async fn sync_with_fallback(
    stack: embassy_net::Stack<'_>,
    servers: &[&str],
) -> Result<DateTime, NtpError> {
    use embassy_time::with_timeout;

    validate_servers(servers)?;

    let mut last_error = NtpError::NoServers;
    for server in servers {
        match with_timeout(NTP_SERVER_ATTEMPT_TIMEOUT, sync_once(stack, server)).await {
            Ok(Ok(utc)) => return Ok(utc),
            Ok(Err(error)) => {
                defmt::warn!("ntp server failed server={} error={:?}", server, error);
                last_error = error;
            }
            Err(_) => {
                defmt::warn!("ntp server failed server={} error={:?}", server, NtpError::Timeout);
                last_error = NtpError::Timeout;
            }
        }
    }

    Err(last_error)
}
```

The timeout wraps the whole per-server attempt, including DNS, socket setup, send, and receive. This keeps fallback and retry behavior bounded if any async network phase stalls.

- [ ] **Step 2: Update Wi-Fi NTP loop**

In `src/wifi.rs`, replace the one-shot NTP `match ntp::sync_once(...)` block and the final 60-second idle loop with:

```rust
loop {
    match ntp::sync_with_fallback(stack, CONFIG.ntp.servers).await {
        Ok(utc) => {
            info!(
                "ntp synced utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
                utc.date.year,
                utc.date.month,
                utc.date.day,
                utc.time.hour,
                utc.time.minute,
                utc.time.second
            );
            time_sync::signal_ntp_utc(utc);
            Timer::after(Duration::from_secs(CONFIG.ntp.sync_interval_secs)).await;
        }
        Err(error) => {
            warn!("ntp sync failed: {:?}", error);
            Timer::after(Duration::from_secs(CONFIG.ntp.retry_interval_secs)).await;
        }
    }
}
```

- [ ] **Step 3: Run host checks**

Run:

```bash
cargo test ntp
cargo test config
cargo clippy --all-targets -- -D warnings
```

Expected: all selected tests pass and host clippy passes.

- [ ] **Step 4: Run or request ARM build**

Run this if real `.secrets/wifi.toml` exists:

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: firmware builds. If `.secrets/wifi.toml` is absent, stop and ask the user to run the ARM build locally with real credentials and report the result. Do not create fake credentials.

- [ ] **Step 5: Commit Tasks 4 and 5 together**

Run:

```bash
git add src/config.rs src/ntp.rs src/wifi.rs
git commit -m "Retry NTP periodically with server fallback"
```

## Task 6: Final Verification And Roadmap Update

**Files:**
- Modify: `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`

- [ ] **Step 1: Run full host verification**

Run:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

Expected: all commands pass.

- [ ] **Step 2: Run or request ARM verification**

Run these if real `.secrets/wifi.toml` exists:

```bash
cargo build --target thumbv6m-none-eabi
cargo clippy --target thumbv6m-none-eabi -- -D warnings
```

Expected: both commands pass. If `.secrets/wifi.toml` is absent, stop and ask the user to run these commands locally with real credentials and report the result. Do not create fake credentials.

- [ ] **Step 3: Hardware verification**

For faster hardware verification only, temporarily set:

```rust
sync_interval_secs: 60,
retry_interval_secs: 30,
```

Run:

```bash
cargo run --target thumbv6m-none-eabi
```

If real `.secrets/wifi.toml` is absent or the hardware is not attached to the agent session, ask the user to run this locally with real credentials and report the RTT evidence. Do not create fake credentials.

Expected RTT evidence:

```text
wifi connected ip=...
ntp resolving
ntp querying
ntp synced utc=...
rtc synced from ntp utc=...
rtc next alarm utc=...
ntp synced utc=...
rtc synced from ntp utc=...
```

Before committing, restore production values:

```rust
sync_interval_secs: 24 * 60 * 60,
retry_interval_secs: 15 * 60,
```

- [ ] **Step 4: Update the roadmap**

In `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`:

- remove `only one NTP sync is attempted after initial DHCP`
- remove `NTP failure logs a warning but does not retry`
- remove `no multiple-server fallback`
- remove `no time zone or daylight-saving support`
- keep `no slew/gradual correction`, but rewrite it as an intentional choice:

```markdown
- RTC corrections are step-based rather than slewed; daily NTP sync bounds drift without a software clock-discipline layer.
```

Add completed-work notes for:

```markdown
- multiple NTP server fallback
- periodic NTP sync after successful DHCP
- retry interval after failed sync attempts
- Europe/Berlin DST-aware alarm scheduling
```

- [ ] **Step 5: Commit Task 6**

Run:

```bash
git add docs/superpowers/plans/2026-05-10-overall-project-roadmap.md
git commit -m "Record periodic NTP and DST support"
```

## Self-Review

- Spec coverage: the plan covers multiple NTP servers, periodic sync, retry/backoff, step correction, Europe/Berlin DST conversion, policy-aware alarm scheduling, tests, ARM checks, and roadmap updates.
- Placeholder scan: no task uses unresolved placeholders; every implementation task names files, functions, commands, and expected results.
- Type consistency: the plan consistently uses `LocalTimePolicy`, `next_alarm_utc_for_policy`, `CONFIG.ntp.servers`, `sync_interval_secs`, and `retry_interval_secs`.
