# Servo PWM Bring-Up Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add an opt-in MG995 servo PWM bring-up path on GPIO16 that drives neutral-settle, target-hold, and neutral-settle pulses without connecting motion to alarms.

**Architecture:** Keep PWM conversion math host-testable in `src/servo.rs`, with the RP2040 hardware driver compiled only for ARM. Gate all boot-time servo movement behind the `servo-bringup` Cargo feature so normal firmware boots do not move the servo.

**Tech Stack:** Rust 2024, Embassy RP2040 PWM, `fixed` for RP PWM divider configuration, defmt, host `cargo test`, ARM `cargo build`, probe-rs hardware run.

---

## File Map

- Modify `Cargo.toml`: add the `servo-bringup` feature and direct ARM dependency on `fixed`.
- Modify `src/lib.rs`: export `servo`.
- Create `src/servo.rs`: PWM constants, pulse-to-compare conversion, host tests, and ARM-only feature-gated `Servo` wrapper.
- Modify `src/config.rs`: strengthen servo config validation for a 20 ms period.
- Modify `src/main.rs`: conditionally construct and run the servo bring-up sequence when `servo-bringup` is enabled.
- Modify `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`: update the current next slice state after implementation.

## Task 1: Add Servo Module With Failing Host Tests

**Files:**
- Create: `src/servo.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Export the servo module**

Add this to `src/lib.rs`:

```rust
pub mod servo;
```

- [ ] **Step 2: Create the servo module with constants and failing tests**

Create `src/servo.rs`:

```rust
pub const PWM_PERIOD_US: u32 = 20_000;
pub const PWM_TOP: u16 = 49_999;
pub const PWM_DIVIDER: u8 = 50;
pub const SERVO_MIN_PULSE_US: u16 = 500;
pub const SERVO_MAX_PULSE_US: u16 = 2_500;
pub const SERVO_BRINGUP_MIN_PULSE_US: u16 = 1_000;
pub const SERVO_BRINGUP_MAX_PULSE_US: u16 = 2_000;
pub const NEUTRAL_SETTLE_MS: u32 = 500;
pub const SERVO_BRINGUP_MAX_HOLD_MS: u32 = 2_000;
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
pub const EXPECTED_SYS_CLOCK_HZ: u32 = 125_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServoError {
    PulseOutOfRange,
    BringupPulseOutOfRange,
    BringupHoldOutOfRange,
}

pub fn pulse_us_to_compare(_pulse_us: u16) -> Result<u16, ServoError> {
    Err(ServoError::PulseOutOfRange)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_pulse_maps_to_expected_compare() {
        assert_eq!(pulse_us_to_compare(1_500), Ok(3_750));
    }

    #[test]
    fn target_pulse_maps_to_expected_compare() {
        assert_eq!(pulse_us_to_compare(2_000), Ok(5_000));
    }

    #[test]
    fn zero_pulse_is_rejected() {
        assert_eq!(pulse_us_to_compare(0), Err(ServoError::PulseOutOfRange));
    }

    #[test]
    fn pulse_below_servo_minimum_is_rejected() {
        assert_eq!(
            pulse_us_to_compare(SERVO_MIN_PULSE_US - 1),
            Err(ServoError::PulseOutOfRange)
        );
    }

    #[test]
    fn pulse_above_servo_maximum_is_rejected() {
        assert_eq!(
            pulse_us_to_compare(SERVO_MAX_PULSE_US + 1),
            Err(ServoError::PulseOutOfRange)
        );
    }
}
```

- [ ] **Step 3: Run targeted tests and verify failure**

Run:

```bash
cargo test servo
```

Expected: compile succeeds, and the `neutral_pulse_maps_to_expected_compare` and `target_pulse_maps_to_expected_compare` tests fail.

## Task 2: Implement Pulse Conversion And Config Validation

**Files:**
- Modify: `src/servo.rs`
- Modify: `src/config.rs`

- [ ] **Step 1: Implement integer pulse conversion**

Replace `pulse_us_to_compare` in `src/servo.rs` with:

```rust
pub fn pulse_us_to_compare(pulse_us: u16) -> Result<u16, ServoError> {
    if !(SERVO_MIN_PULSE_US..=SERVO_MAX_PULSE_US).contains(&pulse_us) {
        return Err(ServoError::PulseOutOfRange);
    }

    let pulse_us = u32::from(pulse_us);
    let ticks_per_period = u32::from(PWM_TOP) + 1;
    let compare = pulse_us * ticks_per_period / PWM_PERIOD_US;

    u16::try_from(compare).map_err(|_| ServoError::PulseOutOfRange)
}

pub fn validate_bringup_sequence(
    neutral_pulse_us: u16,
    target_pulse_us: u16,
    hold_ms: u32,
) -> Result<(), ServoError> {
    if !(SERVO_BRINGUP_MIN_PULSE_US..=SERVO_BRINGUP_MAX_PULSE_US).contains(&neutral_pulse_us) {
        return Err(ServoError::BringupPulseOutOfRange);
    }
    if !(SERVO_BRINGUP_MIN_PULSE_US..=SERVO_BRINGUP_MAX_PULSE_US).contains(&target_pulse_us) {
        return Err(ServoError::BringupPulseOutOfRange);
    }
    if !(1..=SERVO_BRINGUP_MAX_HOLD_MS).contains(&hold_ms) {
        return Err(ServoError::BringupHoldOutOfRange);
    }
    Ok(())
}
```

- [ ] **Step 2: Strengthen servo config tests**

Update `src/config.rs` test imports:

```rust
use crate::servo::{
    PWM_PERIOD_US, SERVO_BRINGUP_MAX_HOLD_MS, SERVO_BRINGUP_MAX_PULSE_US,
    SERVO_BRINGUP_MIN_PULSE_US,
};
use crate::timezone::LocalTimePolicy;
```

Replace the existing `servo_config_is_valid` test with:

```rust
#[test]
fn servo_config_is_valid() {
    let config = config();

    assert_eq!(config.servo.gpio_pin, 16);
    assert!(config.servo.neutral_pulse_us >= SERVO_BRINGUP_MIN_PULSE_US);
    assert!(config.servo.neutral_pulse_us <= SERVO_BRINGUP_MAX_PULSE_US);
    assert!(u32::from(config.servo.neutral_pulse_us) < PWM_PERIOD_US);
    assert!(config.servo.target_pulse_us >= SERVO_BRINGUP_MIN_PULSE_US);
    assert!(config.servo.target_pulse_us <= SERVO_BRINGUP_MAX_PULSE_US);
    assert!(u32::from(config.servo.target_pulse_us) < PWM_PERIOD_US);
    assert!(config.servo.movement_duration_ms > 0);
    assert!(config.servo.movement_duration_ms <= SERVO_BRINGUP_MAX_HOLD_MS);
}
```

- [ ] **Step 3: Run targeted tests and verify pass**

Run:

```bash
cargo test servo
cargo test config::tests::servo_config_is_valid
```

Expected: both commands pass.

- [ ] **Step 4: Commit**

```bash
git add src/lib.rs src/servo.rs src/config.rs
git commit -m "feat: add servo pwm math"
```

## Task 3: Add Servo Bring-Up Feature And ARM Driver

**Files:**
- Modify: `Cargo.toml`
- Modify: `src/servo.rs`

- [ ] **Step 1: Add the Cargo feature and fixed dependency**

Update `Cargo.toml`:

```toml
[features]
servo-bringup = ["embassy-rp/unstable-pac"]

[dependencies]

[target.'cfg(target_arch = "arm")'.dependencies]
cortex-m = "0.7"
cortex-m-rt = "0.7"
cyw43 = { version = "0.3", features = ["defmt"] }
cyw43-pio = { version = "0.3", features = ["defmt"] }
defmt = "0.3"
defmt-rtt = "0.4"
embassy-executor = { version = "0.7", features = ["arch-cortex-m", "executor-thread", "defmt", "task-arena-size-16384"] }
embassy-futures = "0.1"
embassy-net = { version = "0.6", features = ["defmt", "dhcpv4", "dns", "medium-ethernet", "tcp", "udp"] }
embassy-rp = { version = "0.3", features = ["defmt", "time-driver", "critical-section-impl", "rp2040"] }
embassy-sync = "0.6"
embassy-time = { version = "0.4", features = ["defmt"] }
fixed = "1"
panic-probe = { version = "0.3", features = ["print-defmt"] }
static_cell = "2"
portable-atomic = { version = "1", features = ["critical-section"] }
```

- [ ] **Step 2: Add ARM-only feature-gated Servo driver imports and type**

Append this to `src/servo.rs` after the host-tested math:

```rust
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
use embassy_rp::{
    clocks::clk_sys_freq,
    pac,
    peripherals::{PIN_16, PWM_SLICE0},
    pwm::{Config as PwmConfig, Pwm},
};
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
use embassy_time::{Duration, Timer};
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
use fixed::traits::ToFixed;

#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
pub struct Servo<'d> {
    pwm: Pwm<'d>,
}

#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
impl<'d> Servo<'d> {
    pub fn new_gpio16(slice: PWM_SLICE0, pin: PIN_16, neutral_pulse_us: u16) -> Self {
        assert_eq!(clk_sys_freq(), EXPECTED_SYS_CLOCK_HZ);
        validate_bringup_sequence(neutral_pulse_us, neutral_pulse_us, 1).unwrap();
        let mut config = pwm_config();
        config.compare_a = pulse_us_to_compare(neutral_pulse_us).unwrap();

        Self {
            pwm: Pwm::new_output_a(slice, pin, config),
        }
    }

    pub fn set_pulse_us(&mut self, pulse_us: u16) {
        let mut config = pwm_config();
        config.compare_a = pulse_us_to_compare(pulse_us).unwrap();
        self.pwm.set_config(&config);
    }

    pub async fn move_once(
        &mut self,
        neutral_pulse_us: u16,
        target_pulse_us: u16,
        target_hold_ms: u32,
        neutral_settle_ms: u32,
    ) {
        validate_bringup_sequence(neutral_pulse_us, target_pulse_us, target_hold_ms).unwrap();
        self.set_pulse_us(neutral_pulse_us);
        Timer::after(Duration::from_millis(u64::from(neutral_settle_ms))).await;
        self.set_pulse_us(target_pulse_us);
        Timer::after(Duration::from_millis(u64::from(target_hold_ms))).await;
        self.set_pulse_us(neutral_pulse_us);
        Timer::after(Duration::from_millis(u64::from(neutral_settle_ms))).await;
    }

    pub fn deactivate(self) {
        drop(self.pwm);
        set_gpio16_output_low();
    }
}

#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
fn pwm_config() -> PwmConfig {
    let mut config = PwmConfig::default();
    config.phase_correct = false;
    config.divider = PWM_DIVIDER.to_fixed();
    config.top = PWM_TOP;
    config
}

#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
fn set_gpio16_output_low() {
    const GPIO16_BIT: u32 = 1 << 16;

    pac::SIO.gpio_out(0).value_clr().write_value(GPIO16_BIT);
    pac::SIO.gpio_oe(0).value_set().write_value(GPIO16_BIT);
    pac::IO_BANK0.gpio(16).ctrl().write(|w| {
        w.set_funcsel(pac::io::vals::Gpio0ctrlFuncsel::SIO_0 as _);
    });
}
```

- [ ] **Step 3: Run host and ARM lint checks**

Run:

```bash
cargo fmt --check
cargo test servo
cargo clippy --all-targets -- -D warnings
cargo clippy --target thumbv6m-none-eabi --features servo-bringup -- -D warnings
```

Expected: host tests and host clippy pass; ARM feature clippy compiles the ARM-only driver.

- [ ] **Step 4: Run ARM build without feature**

Run:

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: PASS if `.secrets/wifi.toml` exists. If credentials are absent, the build script reports missing credentials; do not create fake credentials.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock src/servo.rs
git commit -m "feat: add arm servo pwm driver"
```

## Task 4: Wire Opt-In Bring-Up Into Main

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Import Servo only for feature-enabled ARM builds**

Add this near the other ARM imports in `src/main.rs`:

```rust
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
use blinds::servo::{validate_bringup_sequence, Servo, NEUTRAL_SETTLE_MS, PWM_PERIOD_US};
```

- [ ] **Step 2: Run the servo sequence only when the feature is enabled**

In `main`, after `info!("blinds firmware boot");`, add:

```rust
    #[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
    {
        info!(
            "servo bring-up enabled gpio={=u8} period_us={=u32} neutral_us={=u16} target_us={=u16} hold_ms={=u32} neutral_settle_ms={=u32}",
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
        .unwrap();

        let mut servo = Servo::new_gpio16(
            peripherals.PWM_SLICE0,
            peripherals.PIN_16,
            CONFIG.servo.neutral_pulse_us,
        );
        servo
            .move_once(
                CONFIG.servo.neutral_pulse_us,
                CONFIG.servo.target_pulse_us,
                CONFIG.servo.movement_duration_ms,
                NEUTRAL_SETTLE_MS,
            )
            .await;
        servo.deactivate();
        info!("servo bring-up complete");
    }
```

This block consumes `PWM_SLICE0` and `PIN_16` only in `servo-bringup` builds. Normal builds keep those peripherals untouched.

- [ ] **Step 3: Run host checks**

Run:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo clippy --target thumbv6m-none-eabi --features servo-bringup -- -D warnings
```

Expected: all pass.

- [ ] **Step 4: Run ARM builds with and without the feature**

Run:

```bash
cargo build --target thumbv6m-none-eabi
cargo build --target thumbv6m-none-eabi --features servo-bringup
```

Expected: both pass if `.secrets/wifi.toml` exists.

- [ ] **Step 5: Commit**

```bash
git add src/main.rs
git commit -m "feat: gate servo bringup motion"
```

## Task 5: Hardware Verification And Roadmap Update

**Files:**
- Modify: `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`
- Modify: `docs/superpowers/plans/2026-05-17-servo-pwm-bringup.md`

- [ ] **Step 1: Verify normal firmware build does not move the servo**

Run:

```bash
cargo run --target thumbv6m-none-eabi
```

Expected:

- no `servo bring-up enabled` log
- no intentional servo motion from the bring-up path
- existing boot, RTC, Wi-Fi, NTP, and alarm logs continue as before

- [ ] **Step 2: Verify feature-enabled servo bring-up**

Confirm power and measurement wiring before connecting the servo signal:

```text
MG995 V+     -> external 5-6 V servo supply
MG995 GND    -> external supply ground and Pico GND
Pico GPIO16  -> scope or logic analyzer input
MG995 signal -> disconnected for the first measurement run
```

Use current protection for the first motion run and keep the servo mechanically safe. The first signal-connected run should not be able to drive blinds or linkage into an end stop.

Run:

```bash
cargo run --target thumbv6m-none-eabi --features servo-bringup
```

Expected:

- `servo bring-up enabled ...` log appears
- GPIO16 carries a 50 Hz waveform
- neutral pulse measures about 1.5 ms
- target pulse measures about 2.0 ms

Stop the firmware, connect the signal wire, and run the same command again:

```text
MG995 signal -> Pico GPIO16
MG995 V+     -> external 5-6 V servo supply
MG995 GND    -> external supply ground and Pico GND
```

Expected:

- `servo bring-up enabled ...` log appears
- neutral is held before movement
- servo moves once and returns to neutral
- neutral is held before GPIO16 is left output-low
- `servo bring-up complete` log appears
- power down the servo supply or disconnect the signal before changing the mechanical setup

- [ ] **Step 3: Record verification in this plan**

Append a section to `docs/superpowers/plans/2026-05-17-servo-pwm-bringup.md`:

```markdown
## Verification Results

Date: 2026-05-17

- `cargo fmt --check`: PASS
- `cargo test`: PASS
- `cargo clippy --all-targets -- -D warnings`: PASS
- `cargo clippy --target thumbv6m-none-eabi --features servo-bringup -- -D warnings`: PASS
- `cargo build --target thumbv6m-none-eabi`: PASS
- `cargo build --target thumbv6m-none-eabi --features servo-bringup`: PASS
- `cargo run --target thumbv6m-none-eabi`: PASS, no servo bring-up motion
- `cargo run --target thumbv6m-none-eabi --features servo-bringup`: PASS, GPIO16 50 Hz PWM observed before connecting signal; MG995 held neutral, moved target, returned to neutral, and GPIO16 was left output-low after connecting signal
```

If hardware verification is not run, replace only the hardware-run lines with:

```markdown
- `cargo run --target thumbv6m-none-eabi`: NOT RUN, normal non-feature hardware run pending
- `cargo run --target thumbv6m-none-eabi --features servo-bringup`: PASS, MG995 moved once, returned to neutral, and was disconnected after the run
```

- [ ] **Step 4: Update the roadmap**

In `docs/superpowers/plans/2026-05-10-overall-project-roadmap.md`, replace the `Next Slice: Servo PWM Bring-Up` section with a completed summary and make `Alarm-to-Servo Integration` the next slice.

Use this text:

```markdown
## Completed Slice: Servo PWM Bring-Up

Implemented in:

- `src/servo.rs`
- `src/main.rs`
- `src/config.rs`

Features:

- host-tested servo PWM pulse conversion
- GPIO16 / PWM slice 0 channel A hardware driver for MG995 bring-up
- 50 Hz / 20 ms PWM period
- configured neutral and target pulse widths
- bring-up pulse bounds of `1000..=2000 us`
- bring-up target hold cap of `2000 ms`
- opt-in `servo-bringup` Cargo feature
- feature-enabled one-shot movement sequence with neutral pre-hold, target hold, and neutral post-hold
- ARM runtime clock check before PWM setup
- inactive output-low GPIO16 state after the bring-up sequence

Current limitation:

- servo motion is not connected to daily alarm events yet

## Next Slice: Alarm-to-Servo Integration
```

Keep the existing alarm-to-servo flow and boundary text under the renamed next slice.

- [ ] **Step 5: Commit docs**

```bash
git add docs/superpowers/plans/2026-05-10-overall-project-roadmap.md docs/superpowers/plans/2026-05-17-servo-pwm-bringup.md
git commit -m "docs: record servo pwm bringup"
```

## Final Verification

Run:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo clippy --target thumbv6m-none-eabi --features servo-bringup -- -D warnings
cargo build --target thumbv6m-none-eabi
cargo build --target thumbv6m-none-eabi --features servo-bringup
```

Expected:

- formatting passes
- all host tests pass
- host and ARM feature clippy report no warnings
- both ARM firmware builds pass when real Wi-Fi credentials are present

Hardware verification:

```bash
cargo run --target thumbv6m-none-eabi --features servo-bringup
```

Expected:

- one opt-in MG995 movement sequence with neutral pre-hold and post-hold
- no normal-boot servo movement without the feature

## Verification Results

Date: 2026-05-17

- `cargo fmt --check`: PASS
- `cargo test`: PASS, 66 lib tests and 0 main tests passed
- `cargo clippy --all-targets -- -D warnings`: PASS
- `cargo clippy --target thumbv6m-none-eabi --features servo-bringup -- -D warnings`: PASS
- `cargo build --target thumbv6m-none-eabi`: PASS
- `cargo build --target thumbv6m-none-eabi --features servo-bringup`: PASS
- `cargo run --target thumbv6m-none-eabi`: NOT RUN, normal non-feature hardware run pending
- `cargo run --target thumbv6m-none-eabi --features servo-bringup`: PASS, MG995 moved once, returned to neutral, and was disconnected after the run
