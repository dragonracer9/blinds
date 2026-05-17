# Alarm To Servo Integration Design

## Goal

Connect a validated daily alarm fire event to one configured servo movement, so the firmware can complete the core product loop from RTC alarm to blind actuation.

## Scope

In scope:

- Move the servo once when `DailyAlarm::check(...)` returns `AlarmDecision::Fire`.
- Reuse the existing configured movement: neutral settle, target hold, neutral settle.
- Keep `DailyAlarm` as the only authority for whether a local-day alarm has fired.
- Keep time, timezone, NTP, and RTC alarm scheduling decisions out of the servo module.
- Keep servo movement disabled unless an explicit Cargo feature enables production alarm actuation.
- Add host tests around the alarm-to-actuator decision boundary.
- Add ARM build verification for the feature-enabled firmware.

Out of scope:

- Changing the servo pulse values or movement profile.
- Runtime servo calibration.
- Runtime GPIO selection.
- Flash persistence of `last_fired_local_day`.
- Production boot policy for untrusted RTC time.
- Wi-Fi reconnect hardening.
- Closed-loop servo position feedback.

## Feature Gate

The existing `servo-bringup` feature is for deliberate bench testing at boot. Alarm-driven movement needs a separate feature so normal development firmware and bring-up firmware do not accidentally move the blinds on every alarm event.

Add:

```toml
[features]
alarm-servo = ["embassy-rp/unstable-pac"]
servo-bringup = ["embassy-rp/unstable-pac"]
```

When `alarm-servo` is disabled, alarm firing behavior remains log-only. When it is enabled on ARM, `main.rs` owns a `Servo` instance for the main event loop and calls the movement only after the alarm software guard returns `AlarmDecision::Fire`.

The two features should be mutually exclusive in practice. If both are enabled, the firmware would need two owners for `PWM_SLICE0` and `PIN_16`, so the implementation should reject that combination with a compile-time error.

## Module Boundary

Keep `src/servo.rs` focused on servo control:

- Pure PWM conversion and safety validation remain host-testable.
- The ARM hardware driver continues to own only PWM/GPIO behavior.
- Servo code does not know about alarms, local dates, RTC interrupts, or NTP corrections.

The ARM `Servo` driver should compile for both `servo-bringup` and `alarm-servo`:

```rust
#[cfg(all(target_arch = "arm", any(feature = "servo-bringup", feature = "alarm-servo")))]
pub struct Servo<'d> {
    pwm: embassy_rp::pwm::Pwm<'d>,
}
```

The existing `move_once(...)` behavior is the right actuator primitive for this slice:

```text
neutral pulse
wait neutral_settle_ms
target pulse
wait movement_duration_ms
neutral pulse
wait neutral_settle_ms
```

For alarm integration, the servo should remain initialized at neutral between alarm events rather than being deactivated after each event. This avoids consuming and dropping GPIO/PWM ownership repeatedly and keeps the actuator path simple inside the main loop.

## Alarm Flow

The expected flow is:

```text
RTC alarm IRQ
  -> rtc_alarm::wait()
  -> process_rtc_alarm_event(...)
  -> handle_alarm_event(...)
  -> DailyAlarm::check(...)
  -> AlarmDecision::Fire
  -> run one servo movement
  -> schedule next RTC alarm
```

`process_rtc_alarm_event(...)` should report both the next alarm time and whether actuation is requested. The scheduler must still reschedule the next RTC alarm after every handled RTC alarm event, including idle or duplicate events.

NTP correction catch-up is also an alarm fire path today. If a same-local-day NTP correction crosses the alarm time and `DailyAlarm::check(...)` returns `Fire`, the feature-enabled firmware should run the same servo movement. This keeps the actuator behavior tied to the software alarm decision, not only the hardware RTC interrupt path.

## Error Handling

Servo configuration is static and already validated by host tests. The ARM alarm-servo path should validate the configured sequence once at startup before entering the main loop.

If movement is requested:

- Invalid servo configuration should panic early in feature-enabled builds.
- A pulse conversion failure during movement should panic, matching the existing bring-up behavior.
- RTC alarm rescheduling should still happen after the alarm event is handled.

The daily fire guard is updated before movement. If the servo movement fails by panic, the device will reset or halt depending on panic behavior; this slice does not add persistence to recover or replay the movement.

## Testing

Host tests:

- A small host-testable helper maps `AlarmDecision::Fire` to `true`.
- The helper maps `AlarmDecision::Idle` to `false`.
- Existing `alarm_event_fires_once_and_schedules_next_alarm` test continues to prove duplicate events do not fire twice.
- Config tests continue to prove configured servo values are inside the safe bring-up envelope.

Host commands:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

ARM build commands:

```bash
cargo build --target thumbv6m-none-eabi
cargo build --target thumbv6m-none-eabi --features alarm-servo
cargo clippy --target thumbv6m-none-eabi --features alarm-servo -- -D warnings
```

Hardware verification command:

```bash
cargo run --target thumbv6m-none-eabi --features alarm-servo
```

Expected hardware result:

- Firmware boots and initializes the servo at neutral when `alarm-servo` is enabled.
- The servo does not move on status logs, Wi-Fi events, DHCP, NTP sync success, or idle duplicate alarm decisions.
- The servo moves once when `DailyAlarm` returns `AlarmDecision::Fire`.
- After movement, the servo returns to neutral and the next RTC alarm is scheduled.
- Firmware built without `--features alarm-servo` keeps the current log-only alarm behavior.

## Following Slices

After this slice, the main product loop is complete. The next likely slices are:

- production boot time policy for untrusted RTC seed behavior
- persistence for `last_fired_local_day`
- Wi-Fi reconnect hardening
- servo movement calibration after real blind hardware testing
