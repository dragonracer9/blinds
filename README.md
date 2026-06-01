# Blinds Firmware

Embedded Rust firmware for a Raspberry Pi Pico WH that opens blinds once per day with a servo.

The firmware keeps UTC time in the RP2040 RTC, syncs time over Wi-Fi/NTP, schedules the next configured local alarm, and optionally moves a servo on GPIO16 when a software alarm decision fires.

## Hardware

- Raspberry Pi Pico WH, RP2040
- CYW43439 Wi-Fi, using vendored firmware blobs in `firmware/cyw43/`
- Servo signal on GPIO16 / PWM slice 0 channel A
- SWD probe supported through `probe-rs`

Current servo settings are in `src/config.rs`:

- neutral pulse: `1500 us`
- alarm target pulses: `1700 us` at 06:00 and 18:00; `1300 us` at 07:30 and 22:00
- movement duration: `500 ms`

## Wi-Fi Credentials

ARM firmware builds require local credentials:

```toml
# .secrets/wifi.toml
ssid = "network"
password = "password"
```

The `.secrets/*.toml` files are ignored by git. Credentials are compiled into the local firmware image and target artifacts.

## Build And Check

Host checks:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

Firmware build:

```bash
cargo build --target thumbv6m-none-eabi
```

Normal alarm servo build:

```bash
cargo build --target thumbv6m-none-eabi --features alarm-servo
```

Flash/run the normal alarm servo firmware:

```bash
cargo run --target thumbv6m-none-eabi --features alarm-servo
```

Release flash/run:

```bash
cargo run --release --target thumbv6m-none-eabi --features alarm-servo
```

The configured runner is:

```text
probe-rs run --chip RP2040 --protocol swd --speed 1000 --rtt-scan-memory
```

## Test-Fire Build

`alarm-servo-test-fire` seeds the RTC close to the alarm time so hardware movement can be checked quickly. It is deliberately fenced so it cannot be used by accident.

To build or run it, set the explicit opt-in:

```bash
BLINDS_ALLOW_ALARM_SERVO_TEST_FIRE=1 cargo run --target thumbv6m-none-eabi --features alarm-servo-test-fire
```

Without `BLINDS_ALLOW_ALARM_SERVO_TEST_FIRE=1`, builds with `alarm-servo-test-fire` fail at compile time.

## Local Operating Notes

- The RTC stores UTC.
- Alarms are configured in `src/config.rs`. The default configuration has 06:00, 07:30, 18:00, and 22:00 Europe/Berlin local alarms, including daylight-saving transitions.
- Each alarm has its own servo target pulse. The default 07:30 and 22:00 targets are symmetrically opposite the 06:00 and 18:00 targets around the neutral pulse.
- The RTC hardware is programmed for the earliest pending configured alarm; after it fires, firmware checks all configured alarm instances and schedules the next earliest one.
- Each software alarm guard fires at most once per local day while firmware state is retained.
- The servo is treated as a button pusher: with `alarm-servo`, it does a small boot preflight around neutral, releases the signal low between active windows, and moves once per alarm fire.
- The onboard LED double-blinks after Wi-Fi/DHCP connects and triple-blinks after each successful NTP sync.
- Wi-Fi/NTP corrects RTC drift periodically. If networking is unavailable, the RTC alarm loop still runs from the last known RTC time.

## Known Caveats

- Each alarm's `last_fired_local_day` is RAM-only. If the device reboots after an alarm has already fired, it can fire again on the same local day.
- The startup RTC seed is a bring-up fallback. Normal correctness depends on a successful NTP sync after boot.
- Wi-Fi reconnect hardening after a post-boot connection drop is not implemented.
- This project is intended for a local, physically accessible device, not unattended fleet deployment.
