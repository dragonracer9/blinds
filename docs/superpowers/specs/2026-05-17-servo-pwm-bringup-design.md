# Servo PWM Bring-Up Design

## Goal

Prove that the Raspberry Pi Pico WH can drive an MG995 hobby servo from GPIO16 using stable 50 Hz PWM, without connecting servo movement to the daily alarm yet.

## Scope

In scope:

- Configure GPIO16 as PWM slice 0 channel A.
- Generate a 20 ms PWM period for a standard 50 Hz hobby-servo signal.
- Generate configured neutral and target pulse widths.
- Add a compile-time bring-up flag so the servo test can be enabled on demand.
- When the flag is enabled, run one movement sequence: neutral settle, target hold, neutral settle.
- Keep pure PWM math host-testable.
- Document MG995 electrical constraints and hardware verification steps.

Out of scope:

- Moving the servo when `DailyAlarm` fires.
- Runtime servo enable or calibration UI.
- Runtime GPIO selection.
- Flash persistence.
- Closed-loop position feedback.
- Servo acceleration, easing, or repeated motion profiles.

## Servo Model And Electrical Constraints

The target servo is an MG995-class metal-gear hobby servo. It expects a repeated servo-control pulse, typically at 50 Hz with a 20 ms period. The existing configuration values define a conservative first test:

- neutral pulse: `1500 us`
- target pulse: `2000 us`
- movement hold: `1000 ms`
- neutral settle before and after target movement: `500 ms`

For this slice, accepted servo pulses are split into two ranges:

- absolute servo sanity envelope: `500..=2500 us`
- bring-up configuration envelope: `1000..=2000 us`

The absolute envelope rejects nonsensical servo pulses before PWM compare calculation. The narrower bring-up envelope is the safety boundary for this first mechanical test; it keeps the initial run away from endpoint-class commands while preserving the configured `1500 us` neutral and `2000 us` target.

The firmware controls only the signal line. The MG995 must be powered from a separate 5-6 V supply capable of handling high transient and stall current. The Pico and servo supply grounds must be common. The servo must not be powered from a GPIO pin or the Pico 3V3 rail. The first signal-connected movement should be run with current protection and a mechanically safe load state.

Reference material used for this design:

- MG995 datasheet listings describe 4.8-7.2 V operation, 20 ms / 50 Hz PWM, and metal-gear hobby-servo behavior: <https://www.alldatasheet.com/html-pdf/1132435/ETC2/MG995/109/1/MG995.html>
- RobotShop's MG995 manual lists 4.8-7.2 V supply and MG995 operating characteristics: <https://cdn.robotshop.com/media/v/vel/rb-vel-299/pdf/servo-mg995-user-manual.pdf>

## Compile-Time Bring-Up Flag

The servo movement test must not run on normal boots. Add a Cargo feature:

```toml
[features]
servo-bringup = ["embassy-rp/unstable-pac"]
```

`main.rs` only claims the servo PWM peripherals and runs the test sequence when both conditions are true:

```rust
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
```

Normal firmware builds without `--features servo-bringup` leave GPIO16 and PWM slice 0 unused by the servo module. This avoids unexpected motion at every boot while still making the test easy to rerun:

```bash
cargo run --target thumbv6m-none-eabi --features servo-bringup
```

## PWM Configuration

GPIO16 maps to PWM slice 0 channel A on RP2040. This slice is not currently used by the Wi-Fi PIO/SPI setup, RTC, or debug path.

Use the RP2040 system clock assumption used by `embassy-rp` defaults: 125 MHz. The ARM driver must check `embassy_rp::clocks::clk_sys_freq()` before enabling PWM and fail early unless it is `125_000_000`. Configure PWM with:

- `phase_correct = false`
- `divider = 50`
- `top = 49_999`

This yields:

```text
period = (top + 1) * divider / 125_000_000
period = 50_000 * 50 / 125_000_000
period = 0.020 s
```

Duty compare values are calculated from pulse width:

```text
compare = pulse_us * (top + 1) / period_us
```

Expected values:

- `1500 us` -> `3750`
- `2000 us` -> `5000`

The implementation should keep this conversion as pure integer math in `src/servo.rs`, with host tests proving the expected values and rejecting pulses outside `500..=2500 us`.

## Module Boundary

Add `src/servo.rs`.

The module has two responsibilities:

- pure PWM math, compiled and tested on host
- ARM-only, `servo-bringup` feature-gated hardware driver around `embassy_rp::pwm::Pwm`

The hardware API should stay small:

```rust
#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
pub struct Servo<'d> {
    pwm: embassy_rp::pwm::Pwm<'d>,
}

#[cfg(all(target_arch = "arm", feature = "servo-bringup"))]
impl<'d> Servo<'d> {
    pub fn new_gpio16(
        slice: embassy_rp::peripherals::PWM_SLICE0,
        pin: embassy_rp::peripherals::PIN_16,
        neutral_pulse_us: u16,
    ) -> Self;

    pub fn set_pulse_us(&mut self, pulse_us: u16);

    pub async fn move_once(
        &mut self,
        neutral_pulse_us: u16,
        target_pulse_us: u16,
        target_hold_ms: u32,
        neutral_settle_ms: u32,
    );

    pub fn deactivate(self);
}
```

The servo module must not know about alarms, local time, NTP, or RTC scheduling. It only performs a requested motion.

## Main Flow

When `servo-bringup` is disabled, `main.rs` keeps its current boot, RTC, Wi-Fi, NTP, and alarm behavior.

When `servo-bringup` is enabled:

1. `main.rs` constructs `Servo::new_gpio16(peripherals.PWM_SLICE0, peripherals.PIN_16, CONFIG.servo.neutral_pulse_us)`.
2. It logs the PWM period and neutral pulse.
3. It holds neutral for `500 ms` so the initial neutral pulse is observable and mechanically meaningful.
4. It commands the target pulse from `CONFIG.servo.target_pulse_us`.
5. It waits `CONFIG.servo.movement_duration_ms`.
6. It returns to neutral.
7. It holds neutral for `500 ms`.
8. It deactivates the servo signal by leaving GPIO16 as a defined output-low.
9. It continues normal firmware operation.

The bring-up motion should happen after peripheral initialization and before entering the main RTC/alarm event loop. Wi-Fi can still be spawned before or after the servo test, but the servo test must not depend on Wi-Fi or NTP.

## Error Handling

The initial configured pulses are static and validated by tests. The feature-enabled ARM path must also validate the bring-up configuration before PWM is enabled. The hardware path should reject pulse widths outside the absolute servo sanity envelope before calculating PWM compare values, and the bring-up configuration must stay inside the narrower first-run envelope:

- neutral pulse must be in the bring-up range `1000..=2000 us`
- target pulse must be in the bring-up range `1000..=2000 us`
- hold duration must be in `1..=2000 ms`
- ARM PWM setup must verify the system clock is `125_000_000 Hz`

Because the bring-up feature is deliberately enabled by the operator, a bad static configuration should fail tests or panic early rather than silently drive an unknown pulse.

## Testing

Host tests:

- configured servo pulse values are in the bring-up range `1000..=2000 us`
- configured servo hold duration is in `1..=2000 ms`
- `1500 us` converts to compare value `3750`
- `2000 us` converts to compare value `5000`
- pulse below `500 us` is rejected
- pulse above `2500 us` is rejected

Host commands:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo clippy --target thumbv6m-none-eabi --features servo-bringup -- -D warnings
```

ARM build commands:

```bash
cargo build --target thumbv6m-none-eabi
cargo build --target thumbv6m-none-eabi --features servo-bringup
```

Hardware verification command:

```bash
cargo run --target thumbv6m-none-eabi --features servo-bringup
```

Safe hardware verification sequence:

1. Connect Pico GND to the external servo supply ground.
2. Keep the MG995 signal wire disconnected.
3. Run the feature-enabled firmware and measure GPIO16 with a scope or logic analyzer.
4. Confirm 50 Hz PWM, about 1.5 ms neutral pulse, and about 2.0 ms target pulse.
5. Stop firmware, connect the MG995 signal wire to GPIO16 with the servo mechanically safe and current protected, and rerun the feature-enabled firmware.
6. After the run, power down the servo supply or disconnect the signal before changing the mechanical setup.

Expected hardware result:

- firmware logs that servo bring-up is enabled
- signal on GPIO16 is a 50 Hz PWM waveform
- neutral pulse is approximately 1.5 ms
- target pulse is approximately 2.0 ms
- the servo starts from neutral, moves once to the target position, returns to neutral, and then GPIO16 is left output-low
- subsequent boots without `--features servo-bringup` do not run the motion test

## Following Slice

The next slice should connect `AlarmDecision::Fire` to one servo movement. That slice should reuse the servo API and keep `DailyAlarm` as the authority for whether the movement should happen.
