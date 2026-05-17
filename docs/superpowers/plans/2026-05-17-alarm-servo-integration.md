# Alarm To Servo Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the configured servo once whenever the software daily alarm decision is `AlarmDecision::Fire`.

**Architecture:** Keep alarm authority in `DailyAlarm` and `handle_alarm_event(...)`; add a tiny host-tested decision helper that says whether an alarm event should actuate. Reuse the existing ARM servo driver under a new `alarm-servo` feature, command neutral once at boot, release the signal low between active events, and call `move_once(...)` only on fire decisions.

**Mechanical assumption:** The servo is a button pusher, not a load-bearing blind-position actuator. The configured neutral pulse is the expected "not pressing the button" position, so brief neutraling on `alarm-servo` boot is intentional. No holding torque is required while the servo is inactive, so releasing GPIO16 low between active movement windows is acceptable for this hardware setup.

**Tech Stack:** Rust 2024, no-std firmware on RP2040, Embassy executor, Embassy RP PWM, host `cargo test`, ARM `cargo build`/`cargo clippy`, probe-rs hardware run.

---

## File Map

- Modify `Cargo.toml`: add `alarm-servo` feature and reject `alarm-servo` plus `servo-bringup` together.
- Modify `src/servo.rs`: compile the ARM servo driver for either `servo-bringup` or `alarm-servo`, and add a non-consuming low-signal release primitive.
- Modify `src/alarm.rs`: add a host-tested `should_actuate(...)` helper for the alarm decision boundary.
- Modify `src/main.rs`: initialize the servo under `alarm-servo`, run movement when alarm decisions fire, and keep existing log-only behavior without the feature.
- Modify `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`: update current position after implementation.

## Task 1: Add Alarm Actuation Decision Helper

**Files:**
- Modify: `src/alarm.rs`

- [ ] **Step 1: Add failing helper tests**

Add these tests inside the existing `#[cfg(test)] mod tests` in `src/alarm.rs`:

```rust
#[test]
fn fire_decision_requests_actuation() {
    assert!(super::should_actuate(AlarmDecision::Fire));
}

#[test]
fn idle_decision_does_not_request_actuation() {
    assert!(!super::should_actuate(AlarmDecision::Idle));
}
```

- [ ] **Step 2: Run targeted tests and verify failure**

Run:

```bash
cargo test alarm::tests
```

Expected: compile fails because `should_actuate` is not defined.

- [ ] **Step 3: Add the helper**

Add this near `handle_alarm_event(...)` in `src/alarm.rs`:

```rust
pub fn should_actuate(decision: AlarmDecision) -> bool {
    decision == AlarmDecision::Fire
}
```

- [ ] **Step 4: Run targeted tests and verify pass**

Run:

```bash
cargo test alarm::tests
```

Expected: all alarm tests pass, including `fire_decision_requests_actuation` and `idle_decision_does_not_request_actuation`.

- [ ] **Step 5: Commit**

```bash
git add src/alarm.rs
git commit -m "feat: add alarm actuation decision"
```

## Task 2: Add Alarm Servo Feature Gate

**Files:**
- Modify: `Cargo.toml`
- Modify: `src/servo.rs`

- [ ] **Step 1: Add the Cargo feature**

Update the `[features]` section in `Cargo.toml` to include:

```toml
[features]
alarm-servo = ["embassy-rp/unstable-pac"]
servo-bringup = ["embassy-rp/unstable-pac"]
```

- [ ] **Step 2: Reject conflicting servo feature modes**

Add this near the top of `src/servo.rs`, after the constants:

```rust
#[cfg(all(feature = "alarm-servo", feature = "servo-bringup"))]
compile_error!("features `alarm-servo` and `servo-bringup` both claim GPIO16/PWM_SLICE0; enable only one");
```

- [ ] **Step 3: Expand ARM servo cfg gates**

In `src/servo.rs`, replace each occurrence of:

```rust
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
```

with:

```rust
#[cfg(all(target_arch = "arm", any(feature = "servo-bringup", feature = "alarm-servo")))]
```

This must apply to `EXPECTED_SYS_CLOCK_HZ`, the `arm` module, and `pub use arm::Servo`.

- [ ] **Step 4: Run host tests**

Run:

```bash
cargo test servo
```

Expected: servo tests pass.

- [ ] **Step 5: Run ARM feature build**

Run:

```bash
cargo build --target thumbv6m-none-eabi --features alarm-servo
```

Expected: firmware builds for ARM with the new feature.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml src/servo.rs
git commit -m "feat: gate alarm servo driver"
```

## Task 3: Wire Servo Movement To Alarm Fire Events

**Files:**
- Modify: `src/servo.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Import the alarm actuation helper**

Change the ARM alarm import in `src/main.rs` from:

```rust
use blinds::alarm::{handle_alarm_event, should_check_alarm_after_ntp_correction};
```

to:

```rust
use blinds::alarm::{handle_alarm_event, should_actuate, should_check_alarm_after_ntp_correction};
```

- [ ] **Step 2: Import servo types for both servo features**

Replace the existing servo import cfg in `src/main.rs`:

```rust
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
use blinds::servo::{NEUTRAL_SETTLE_MS, PWM_PERIOD_US, Servo, validate_bringup_sequence};
```

with:

```rust
#[cfg(all(target_arch = "arm", any(feature = "servo-bringup", feature = "alarm-servo")))]
use blinds::servo::{NEUTRAL_SETTLE_MS, PWM_PERIOD_US, Servo, validate_bringup_sequence};
```

- [ ] **Step 3: Add a non-consuming servo signal release**

In `src/servo.rs`, add an ARM-only method on `Servo`:

```rust
pub fn release_signal(&mut self) {
    let mut config = PwmConfig::default();
    config.divider = PWM_DIVIDER.to_fixed();
    config.top = PWM_TOP;
    config.compare_a = 0;
    config.compare_b = 0;
    self.pwm.set_config(&config);
}
```

Keep `deactivate(self)` for `servo-bringup`. `release_signal(...)` is for alarm mode, where `main.rs` should retain ownership of the PWM slice and pin across the main loop while leaving GPIO16 low between active movement windows.

- [ ] **Step 4: Initialize, neutral, and release the alarm servo at boot**

Add this after `info!("blinds firmware boot");` and before the existing `servo-bringup` block:

```rust
#[cfg(all(target_arch = "arm", feature = "alarm-servo"))]
let mut alarm_servo = {
    info!(
        "alarm servo enabled gpio={=u8} period_us={=u32} neutral_us={=u16} target_us={=u16} hold_ms={=u32} neutral_settle_ms={=u32}",
        CONFIG.servo.gpio_pin,
        PWM_PERIOD_US,
        CONFIG.servo.neutral_pulse_us,
        CONFIG.servo.target_pulse_us,
        CONFIG.servo.movement_duration_ms,
        NEUTRAL_SETTLE_MS
    );
    validate_bringup_sequence(
        CONFIG.servo.neutral_pulse_us,
        CONFIG.servo.target_pulse_us,
        CONFIG.servo.movement_duration_ms,
    )
    .expect("alarm servo config outside safety bounds");

    let mut servo = Servo::new_gpio16(
        peripherals.PWM_SLICE0,
        peripherals.PIN_16,
        CONFIG.servo.neutral_pulse_us,
    );
    embassy_time::Timer::after(embassy_time::Duration::from_millis(u64::from(
        NEUTRAL_SETTLE_MS,
    )))
    .await;
    servo.release_signal();
    info!("alarm servo neutralized and released");
    servo
};
```

- [ ] **Step 5: Update the RTC alarm processing function signature**

Change `process_rtc_alarm_event(...)` from:

```rust
fn process_rtc_alarm_event(rtc: &mut RtcClock<'_>, alarm: &mut DailyAlarm) -> Option<DateTime> {
```

to:

```rust
async fn process_rtc_alarm_event(
    rtc: &mut RtcClock<'_>,
    alarm: &mut DailyAlarm,
    #[cfg(feature = "alarm-servo")] servo: &mut Servo<'_>,
) -> Option<DateTime> {
```

- [ ] **Step 6: Run servo movement on fire decisions**

Inside `process_rtc_alarm_event(...)`, replace:

```rust
if event.decision == AlarmDecision::Fire {
    info!(
        "alarm fired utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
        now.date.year,
        now.date.month,
        now.date.day,
        now.time.hour,
        now.time.minute,
        now.time.second
    );
}
```

with:

```rust
if should_actuate(event.decision) {
    info!(
        "alarm fired utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
        now.date.year,
        now.date.month,
        now.date.day,
        now.time.hour,
        now.time.minute,
        now.time.second
    );

    #[cfg(feature = "alarm-servo")]
    {
        servo
            .move_once(
                CONFIG.servo.neutral_pulse_us,
                CONFIG.servo.target_pulse_us,
                CONFIG.servo.movement_duration_ms,
                NEUTRAL_SETTLE_MS,
            )
            .await;
        servo.release_signal();
        info!("alarm servo movement complete");
    }
}
```

- [ ] **Step 7: Await RTC alarm event calls**

Update each call to `process_rtc_alarm_event(&mut rtc, &mut alarm)` in `src/main.rs`.

Without the feature, the call should be:

```rust
process_rtc_alarm_event(&mut rtc, &mut alarm).await
```

With the feature, the call should be:

```rust
process_rtc_alarm_event(&mut rtc, &mut alarm, &mut alarm_servo).await
```

Use small cfg-gated helper calls at each callsite, for example:

```rust
#[cfg(feature = "alarm-servo")]
let processed = process_rtc_alarm_event(&mut rtc, &mut alarm, &mut alarm_servo).await;
#[cfg(not(feature = "alarm-servo"))]
let processed = process_rtc_alarm_event(&mut rtc, &mut alarm).await;

if let Some(next_alarm) = processed {
    scheduled_alarm_utc = Some(next_alarm);
}
```

- [ ] **Step 8: Run host checks**

Run:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

Expected: all host checks pass.

- [ ] **Step 9: Run ARM alarm-servo build**

Run:

```bash
cargo build --target thumbv6m-none-eabi --features alarm-servo
cargo clippy --target thumbv6m-none-eabi --features alarm-servo -- -D warnings
```

Expected: feature-enabled firmware builds and clippy passes.

- [ ] **Step 10: Commit**

```bash
git add src/servo.rs src/main.rs
git commit -m "feat: move servo on alarm fire"
```

## Task 4: Add NTP Correction Actuation Path

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Update NTP correction fire branch**

In the existing `if should_check_alarm { ... }` branch inside the NTP sync handling path, replace:

```rust
if decision == AlarmDecision::Fire {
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
```

with:

```rust
if should_actuate(decision) {
    info!(
        "alarm fired after ntp correction utc={=u16}-{=u8}-{=u8} {=u8}:{=u8}:{=u8}",
        utc.date.year,
        utc.date.month,
        utc.date.day,
        utc.time.hour,
        utc.time.minute,
        utc.time.second
    );

    #[cfg(feature = "alarm-servo")]
    {
        alarm_servo
            .move_once(
                CONFIG.servo.neutral_pulse_us,
                CONFIG.servo.target_pulse_us,
                CONFIG.servo.movement_duration_ms,
                NEUTRAL_SETTLE_MS,
            )
            .await;
        alarm_servo.release_signal();
        info!("alarm servo movement complete after ntp correction");
    }
}
```

- [ ] **Step 2: Remove the now-unused direct alarm decision import**

After both direct `AlarmDecision::Fire` checks have been replaced with `should_actuate(...)`, remove `AlarmDecision` from the ARM clock import in `src/main.rs`:

```rust
use blinds::clock::{Clock, DailyAlarm, DateTime};
```

- [ ] **Step 3: Run focused alarm tests**

Run:

```bash
cargo test alarm
```

Expected: alarm tests pass.

- [ ] **Step 4: Run full verification**

Run:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --target thumbv6m-none-eabi --features alarm-servo
cargo clippy --target thumbv6m-none-eabi --features alarm-servo -- -D warnings
```

Expected: all checks pass.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "feat: actuate after ntp alarm catchup"
```

## Task 5: Update Roadmap And Record Hardware Verification

**Files:**
- Modify: `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`
- Modify: `docs/superpowers/plans/2026-05-17-alarm-servo-integration.md`

- [ ] **Step 1: Update roadmap current position**

In `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`, move `Alarm-to-Servo Integration` from next slice to completed slice after implementation. The completed slice should state:

```markdown
## Completed Slice: Alarm-to-Servo Integration

Implemented in:

- `src/alarm.rs`
- `src/servo.rs`
- `src/main.rs`
- `Cargo.toml`

Features:

- `alarm-servo` Cargo feature for alarm-driven movement
- compile-time conflict with `servo-bringup`
- boot neutraling followed by low-signal release
- alarm fire decisions mapped to one configured servo movement
- NTP correction catch-up fire decisions mapped to the same servo movement
- servo signal released low between active movement windows
- normal builds keep log-only alarm behavior

Current limitations:

- last-fired alarm state is still RAM-only
- production boot policy for untrusted RTC time remains deferred
- hardware verification should be recorded in the alarm-servo plan
```

- [ ] **Step 2: Add hardware verification section to this plan**

Append this section to `docs/superpowers/plans/2026-05-17-alarm-servo-integration.md` before hardware is run:

```markdown
## Hardware Verification

- Status: Not run yet. This plan was written before implementation.
- Required command: `cargo run --target thumbv6m-none-eabi --features alarm-servo`
- Required setup: use a temporary deterministic alarm-test seed or equivalent documented trigger so `DailyAlarm` reaches `AlarmDecision::Fire` during the test run.
- Required evidence: boot log with `alarm servo enabled`, boot neutraling followed by low signal, one alarm-approved servo movement, `alarm servo movement complete`, low signal after movement, and next RTC alarm scheduling log.
```

After running the hardware test, replace the section with the concrete date, command, result, and observed log evidence.

- [ ] **Step 3: Run docs-neutral checks**

Run:

```bash
cargo fmt --check
cargo test
```

Expected: formatting and tests still pass.

- [ ] **Step 4: Commit**

```bash
git add docs/superpowers/plans/2026-05-10-overall-project-roadmap.md docs/superpowers/plans/2026-05-17-alarm-servo-integration.md
git commit -m "docs: record alarm servo integration"
```

## Hardware Verification

- Date: 2026-05-17
- Result: PASS
- Command: `cargo run --target thumbv6m-none-eabi --features alarm-servo-test-fire`
- Setup: forced-fire test seed enabled; servo first-run behavior had already looked good before this forced alarm run.
- Evidence:
  - boot log included `blinds firmware boot`
  - alarm-servo initialization logged `alarm servo enabled gpio=16 period_us=20000 neutral_us=1500 target_us=2000 hold_ms=1000 neutral_settle_ms=500`
  - boot neutraling completed with `alarm servo neutralized and released`
  - forced-fire seed was active: `alarm servo test fire seed enabled`
  - RTC was seeded to `2026-5-10 3:59:50`
  - next alarm was scheduled for `2026-5-10 4:0:0`
  - RTC alarm IRQ fired at the scheduled time
  - software guard allowed the event: `alarm fired utc=2026-5-10 4:0:0`
  - servo movement completed: `alarm servo movement complete`
  - next daily alarm was scheduled for `2026-5-11 4:0:0`
  - Wi-Fi join failures occurred during the run but did not block the RTC alarm loop or servo actuation.

## Hardware Verification Procedure

Use this after the implementation passes host and ARM checks:

```bash
cargo run --target thumbv6m-none-eabi --features alarm-servo-test-fire
```

Before running hardware, use a temporary deterministic alarm-test seed or equivalent documented trigger so an alarm fire occurs during the run. Do not leave that temporary test seed in production code.

Electrical and mechanical safety requirements:

- Power the MG995 from a separate 5-6 V supply with suitable transient/stall-current capacity.
- Connect Pico ground and servo supply ground together.
- Do not power the servo from a GPIO pin or the Pico 3V3 rail.
- First run with the servo signal disconnected and confirm GPIO16 on a scope or logic analyzer.
- Confirm boot neutral pulse, low signal after boot release, alarm movement pulses, and low signal after movement.
- Connect the signal only when the blind linkage is mechanically safe and current protected.

Expected behavior:

- Boot log includes `alarm servo enabled`.
- GPIO16 outputs the neutral servo pulse at boot, then is released low while waiting.
- No servo movement occurs from Wi-Fi, DHCP, NTP sync, or RTC status logs.
- When a software-approved alarm fire occurs, the servo moves once to the configured target and returns to neutral.
- The firmware logs `alarm servo movement complete`.
- GPIO16 is released low after the movement.
- The next RTC alarm is scheduled after the alarm event.
