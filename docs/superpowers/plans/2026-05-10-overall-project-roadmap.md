# Blinds Controller Overall Project Roadmap

Last updated: 2026-05-17

## Project Goal

Build embedded Rust firmware for a Raspberry Pi Pico WH that:

- keeps UTC time using the RP2040 RTC
- corrects RTC drift over Wi-Fi/NTP
- triggers a Europe/Berlin local alarm at 06:00 once per day
- drives a servo through PWM to move blinds to a configured angle and back to neutral

## Current Hardware Target

- Board: Raspberry Pi Pico WH, 2022 generation
- MCU: RP2040
- Wi-Fi chip: CYW43439
- Runtime: Embassy
- Flash/debug: probe-rs over SWD

## Current Position

The project has a working timekeeping, network-time, and alarm-actuation foundation. The firmware can boot on RP2040, seed and run the RTC, schedule a daily RTC alarm, handle RTC alarm interrupts through the software alarm guard, bring up CYW43439 Wi-Fi, acquire DHCP, periodically sync NTP using multiple-server fallback, update the RTC from NTP UTC, reschedule the next Europe/Berlin local alarm from corrected time, and optionally actuate the configured servo once when the software alarm decision fires.

The remaining product path is mostly production policy and robustness:

- decide whether alarm fire history must survive reboot
- replace bring-up shortcuts with production boot and recovery behavior

## Completed Work

### Clock/Alarm Core

Implemented in:

- `src/clock.rs`
- `src/alarm.rs`

Features:

- `Date`, `Time`, `DateTime`
- fixed UTC offset and Europe/Berlin local time conversion
- `DailyAlarm`
- `DailyAlarm::new_with_last_fired(...)`
- once-per-local-day guard
- `next_alarm_utc`
- `Clock` trait and host-test fake clock
- host unit tests

### Embassy RP2040 Bring-Up

Implemented in:

- `.cargo/config.toml`
- `memory.x`
- `src/main.rs`
- `Cargo.toml`

Features:

- `thumbv6m-none-eabi` build
- Embassy executor
- defmt RTT logging
- probe-rs runner
- working `.boot2` placement through Embassy RP `link-rp.x`

### RTC Hardware Bring-Up

Implemented in:

- `src/rtc_clock.rs`
- `src/main.rs`

Features:

- ARM-only wrapper around `embassy_rp::rtc::Rtc`
- conversion between project and Embassy RTC date/time types
- `Clock` implementation for hardware RTC
- fallible `RtcClock::try_set_utc(...)` for firmware paths that need seed/set error reporting
- RP2040 RTC range validation, including year `<= 4095`
- scheduling exact RTC alarm filter from computed UTC alarm time
- seed UTC time for bring-up
- RTC status logging every 1 second in debug and 30 seconds in release

### RTC IRQ Bridge

Implemented in:

- `src/rtc_alarm.rs`
- `src/main.rs`
- `src/alarm.rs`

Features:

- `RTC_IRQ` handler
- async signal bridge from interrupt context to the main Embassy task
- RTC interrupt clearing
- `DailyAlarm` check on alarm notification
- `alarm fired` logging when the software guard allows the event
- next daily alarm reschedule after each handled alarm
- helpers to disable, reset, and nonblockingly drain the alarm signal during NTP reschedules

### Compile-Time Configuration

Implemented in:

- `src/config.rs`

Features:

- alarm hour/minute and local time policy
- RTC debug/release status log intervals
- servo GPIO and pulse/movement settings
- Wi-Fi credential source marker
- NTP servers, sync interval, and retry interval settings

Current values:

- alarm: 06:00 Europe/Berlin local time
- servo GPIO: `16`
- neutral pulse: `1500 us`
- target pulse: `2000 us`
- movement duration: `1000 ms`
- NTP servers: `pool.ntp.org`, `time.google.com`, `time.cloudflare.com`
- NTP sync interval: `24 hours`
- NTP retry interval: `15 minutes`

### Wi-Fi Bring-Up

Implemented in:

- `src/wifi.rs`
- `build.rs`
- `firmware/cyw43/`
- `Cargo.toml`

Features:

- CYW43439 firmware and CLM blob inclusion
- PIO/SPI CYW43 transport
- CYW43 runner task
- embassy-net runner task
- DHCPv4 stack setup
- WPA2 station join with retry before first connection
- build-time Wi-Fi credentials from ignored `.secrets/wifi.toml`
- acquired IPv4 config logging

Current limitations:

- credentials are compiled into the local firmware image and target artifacts
- reconnect policy after a successful connection drops is deferred
- host builds/tests do not require credentials, but ARM firmware builds do

### NTP Sync And Local Alarm Scheduling

Implemented in:

- `src/ntp.rs`
- `src/timezone.rs`
- `src/time_sync.rs`
- `src/wifi.rs`
- `src/main.rs`

Features:

- pure SNTP request builder
- pure SNTP response validation and parsing
- Unix timestamp to project `DateTime` conversion
- DNS lookup for configured NTP hostname
- UDP query to port 123
- response endpoint validation
- timeout/error mapping through `NtpError`
- multiple NTP server fallback
- periodic NTP sync after successful DHCP
- retry interval after failed sync attempts
- `time_sync` signal from Wi-Fi/NTP task back to `main.rs`
- RTC update and alarm reschedule owned by `main.rs`
- preservation of queued or masked RTC alarm events during NTP correction
- Europe/Berlin DST-aware alarm scheduling

Current limitations:

- RTC corrections are step-based rather than slewed; daily NTP sync bounds drift without a software clock-discipline layer.

Hardware verification was recorded in `docs/superpowers/plans/2026-05-16-ntp-sync.md`:

- Date: 2026-05-17
- Result: PASS
- Evidence included Wi-Fi DHCP, `ntp synced utc=2026-5-17 8:46:23`, `rtc synced from ntp utc=2026-5-17 8:46:23`, and next alarm rescheduled to `2026-5-18 6:0:0`.

## Current Verification State

Known host commands:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

Current host result:

- `cargo fmt --check`: PASS
- `cargo test`: PASS, 59 tests
- `cargo clippy --all-targets -- -D warnings`: PASS

Embedded commands:

```bash
cargo build --target thumbv6m-none-eabi
cargo build --release --target thumbv6m-none-eabi
cargo run --target thumbv6m-none-eabi
```

Current probe-rs runner:

```toml
runner = "probe-rs run --chip RP2040 --protocol swd --speed 1000 --rtt-scan-memory"
```

ARM firmware builds require local credentials:

```toml
# .secrets/wifi.toml
ssid = "network"
password = "password"
```

## Completed Slice: Servo PWM Bring-Up

Implemented in:

- `src/servo.rs`
- `src/config.rs`
- `src/lib.rs`
- `src/main.rs`
- `Cargo.toml`

Features:

- host-tested servo PWM pulse conversion
- GPIO16 / PWM slice 0 channel A hardware driver for MG995 bring-up
- 50 Hz / 20 ms PWM period
- configured neutral and target pulse widths
- bring-up pulse bounds of `1000..=2000 us`
- bring-up target hold cap of `2000 ms`
- opt-in `servo-bringup` Cargo feature
- feature-enabled one-shot movement sequence with neutral pre-hold, target hold, and neutral post-hold
- ARM 125 MHz runtime clock check before PWM setup
- inactive output-low GPIO16 state after the bring-up sequence

Current limitation:

- hardware verification remains pending unless recorded in the servo bring-up plan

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
- `alarm-servo-test-fire` Cargo feature for deterministic forced-fire hardware verification
- normal builds keep log-only alarm behavior

Current limitations:

- last-fired alarm state is still RAM-only
- production boot policy for untrusted RTC time remains deferred

Hardware verification was recorded in `docs/superpowers/plans/2026-05-17-alarm-servo-integration.md`:

- Date: 2026-05-17
- Result: PASS
- Evidence included `alarm servo test fire seed enabled`, `alarm fired utc=2026-5-10 4:0:0`, `alarm servo movement complete`, and next alarm rescheduled to `2026-5-11 4:0:0`.

## Later Slices

### Wi-Fi Reconnect Hardening

Add post-connection recovery behavior:

- detect link loss if the stack exposes a clean signal
- retry join/DHCP after disconnect
- trigger NTP resync after reconnect
- keep RTC alarm loop independent while networking is down

### Production Boot Time Policy

Replace or constrain the current bring-up RTC seed.

Open policy questions:

- should firmware fire alarms before the first successful NTP sync
- how should invalid or uninitialized RTC state be detected
- should startup schedule a conservative alarm, wait for NTP, or use persisted state

### Persistence

Decide whether `last_fired_local_day` must survive reboot.

Options:

- RAM only: simplest, can refire after reboot after 06:00
- flash persistence: avoids reboot duplicate, requires wear-aware storage
- derive from RTC/alarm state: limited protection

### Power/Robustness

Later hardening:

- watchdog
- error counters
- log throttling
- panic/reset observability
- brownout or reboot diagnostics
- lower-power network behavior after periodic sync is implemented

## Current Design Principles

- RTC stores UTC.
- Local alarm time is computed through the configured local time policy.
- Europe/Berlin daylight-saving transitions are handled in alarm scheduling.
- Alarm fires at most once per local day while firmware state is retained.
- Hardware RTC alarm schedules wake/event timing.
- Software `DailyAlarm` remains the authority for whether the blind action fires.
- Servo action consumes an alarm event; it does not decide time/alarm policy.
- `main.rs` owns RTC writes and RTC alarm rescheduling.
- Networking code can report a UTC time, but it does not mutate RTC state directly.

## Open Decisions

- Should alarms be allowed before first NTP sync on a normal production boot?
- Does `last_fired_local_day` need flash persistence?
- What exact servo movement profile should represent "open blinds"?
- What should the reconnect and retry policy be after Wi-Fi drops?
