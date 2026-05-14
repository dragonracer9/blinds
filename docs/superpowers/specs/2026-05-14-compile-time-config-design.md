# Compile-Time Firmware Configuration Design

## Goal

Move firmware settings out of `main.rs` into one typed compile-time configuration module.

This prepares Wi-Fi, NTP, and servo slices without adding runtime configuration, persistence, flash storage, credential loading, or new hardware behavior.

## Scope

In scope:

- Add `src/config.rs`.
- Define typed configuration structs.
- Expose one `pub const CONFIG: FirmwareConfig`.
- Replace hardcoded alarm and RTC status constants in `main.rs`.
- Add placeholder configuration fields for future servo, Wi-Fi, and NTP work.
- Add host tests for static config validity.

Out of scope:

- Wi-Fi bring-up.
- NTP/SNTP client behavior.
- Servo PWM output.
- Flash persistence.
- Runtime parsing.
- Secret storage or credential loading.
- Changing RTC alarm behavior.

## Configuration Shape

`FirmwareConfig` owns grouped settings:

- `AlarmConfig`
  - `hour: u8`
  - `minute: u8`
  - `utc_offset_minutes: i16`
- `RtcConfig`
  - `debug_status_log_interval_secs: u64`
  - `release_status_log_interval_secs: u64`
- `ServoConfig`
  - `gpio_pin: u8`
  - `neutral_pulse_us: u16`
  - `target_pulse_us: u16`
  - `movement_duration_ms: u32`
- `WifiConfig`
  - `credentials_source: CredentialsSource`
- `NtpConfig`
  - `server: &'static str`
  - `sync_interval_secs: u64`

`CredentialsSource` starts as an enum with a placeholder variant, such as `NotConfigured`. This makes missing Wi-Fi credentials explicit without implementing credential handling.

## Runtime Use

`main.rs` imports `CONFIG`.

The current alarm setup changes from module-level constants to:

- `CONFIG.alarm.hour`
- `CONFIG.alarm.minute`
- `CONFIG.alarm.utc_offset_minutes`

Status logging uses a method on `RtcConfig`:

```rust
CONFIG.rtc.status_log_interval_secs()
```

That method returns the debug interval when `debug_assertions` is enabled and the release interval otherwise.

The existing seed time remains in `main.rs` because it is bring-up scaffolding, not product configuration.

## Validation

Config is compile-time data, but tests should catch invalid values before flashing.

Host tests validate:

- alarm hour is less than 24
- alarm minute is less than 60
- RTC status intervals are greater than 0
- servo neutral and target pulse widths are greater than 0
- servo movement duration is greater than 0
- NTP server is not empty
- NTP sync interval is greater than 0

Servo pulse ordering should not be enforced yet. Some installations may need target pulse above or below neutral depending on horn orientation.

## Error Handling

No runtime error handling is added.

Invalid static configuration is treated as a test failure. Firmware behavior stays unchanged for valid config.

## Testing

Required verification:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --target thumbv6m-none-eabi
```

Hardware verification is optional for this slice because behavior should not change. If run, expected RTC alarm logs remain the same as the verified RTC IRQ bridge.

## Later Work

Future slices can consume this module directly:

- Wi-Fi bring-up reads `CONFIG.wifi`.
- NTP sync reads `CONFIG.ntp`.
- Servo PWM bring-up reads `CONFIG.servo`.
- Alarm-to-servo integration keeps time policy in alarm code and movement policy in servo code.
