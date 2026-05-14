# Blinds Controller Overall Project Roadmap

## Project Goal

Build embedded Rust firmware for a Raspberry Pi Pico WH that:

- keeps UTC time using the RP2040 RTC
- corrects RTC drift periodically over Wi-Fi/NTP
- triggers a fixed-offset local alarm at 06:00 once per day
- drives a servo through PWM to move blinds to a configured angle and back to neutral

## Current Hardware Target

- Board: Raspberry Pi Pico WH, 2022 generation
- MCU: RP2040
- Wi-Fi chip: CYW43439
- Runtime: Embassy
- Flash/debug: probe-rs over SWD

## Completed Work

### Clock/Alarm Core

Implemented in `src/clock.rs`.

Features:

- `Date`, `Time`, `DateTime`
- fixed UTC offset conversion
- `DailyAlarm`
- `DailyAlarm::new_with_last_fired(...)`
- once-per-fixed-offset-local-day guard
- `next_alarm_utc`
- `Clock` trait
- host unit tests

Verified:

```bash
cargo test
```

Current host test count: 21.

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

Verified on hardware:

```bash
cargo run --target thumbv6m-none-eabi
```

Observed:

```text
blinds firmware boot
heartbeat
```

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

Verified on hardware:

```text
rtc seeded utc=2026-5-10 5:59:50
rtc next alarm utc=2026-5-10 6:0:0
rtc now utc=2026-5-10 5:59:51
...
rtc now utc=2026-5-10 6:0:0
```

## Current Known Good Commands

Host:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

Embedded:

```bash
cargo build --target thumbv6m-none-eabi
cargo build --release --target thumbv6m-none-eabi
cargo run --target thumbv6m-none-eabi
```

Current probe-rs runner:

```toml
runner = "probe-rs run --chip RP2040 --protocol swd --speed 1000 --rtt-scan-memory"
```

## Next Slice

### RTC IRQ Bridge

Detailed handoff:

- `docs/superpowers/plans/2026-05-10-rtc-irq-bridge-handoff.md`

Goal:

- handle `RTC_IRQ`
- signal an Embassy async task
- clear RTC interrupt
- run `DailyAlarm::check`
- log `alarm fired`
- reschedule next RTC alarm

Expected output:

```text
rtc seeded utc=2026-5-10 5:59:50
rtc next alarm utc=2026-5-10 6:0:0
rtc alarm irq
alarm fired utc=2026-5-10 6:0:0
rtc next alarm utc=2026-5-11 6:0:0
```

Do not add Wi-Fi, NTP, servo, or CYW43 LED in this slice.

## Later Slices

### Configuration

Add explicit firmware configuration for:

- fixed UTC offset minutes
- alarm hour/minute
- servo GPIO pin
- servo neutral pulse
- servo target angle/pulse
- movement duration
- Wi-Fi credentials source
- NTP server
- NTP sync interval, initially 30 minutes

Likely start as constants, then move to a small config module.

### Wi-Fi Bring-Up

Add CYW43439 support for Pico WH:

- CYW43 firmware/blob setup
- Wi-Fi join
- defmt logs for connect/disconnect
- retry behavior

Keep this separate from NTP at first.

### NTP/SNTP Time Sync

Add UTC sync task:

- connect/use Wi-Fi
- query NTP/SNTP server
- set RTC UTC
- reschedule RTC alarm after every successful correction
- preserve once-per-day alarm guard

Important behavior:

- forward/backward time corrections must not duplicate same-day alarm firing
- failed sync keeps using RTC and retries later

### Servo PWM Bring-Up

Add servo output without alarm integration first:

- configure selected GPIO PWM
- generate neutral pulse
- generate target pulse
- move to target and back to neutral
- verify pulse widths with logs or measurement

Keep movement logic independent from clock logic.

### Alarm-to-Servo Integration

Connect the alarm event to servo action:

```text
RTC alarm IRQ
  -> async alarm task
  -> DailyAlarm::check
  -> Fire
  -> servo movement task
```

The alarm task should publish an event; servo code should not own time decisions.

### Persistence

Decide whether `last_fired_local_day` needs to survive reboot.

Options:

- RAM only: simplest, can refire after reboot after 06:00
- flash persistence: avoids reboot duplicate, requires wear-aware storage
- derive from RTC/alarm state: limited protection

Defer until core workflow is running.

### Power/Robustness

Later hardening:

- watchdog
- Wi-Fi reconnect strategy
- RTC invalid/uninitialized detection
- startup behavior before first NTP sync
- error counters/log throttling
- panic/reset observability

## Current Design Principles

- RTC stores UTC.
- Fixed local alarm time is computed as `UTC + fixed_offset_minutes`.
- No daylight-saving handling.
- Alarm fires at most once per fixed-offset local day.
- Hardware RTC alarm schedules wake/event timing.
- Software `DailyAlarm` remains the authority for whether the blind action fires.
- Servo action consumes an alarm event; it does not decide time/alarm policy.

## Open Decisions

- Fixed UTC offset value for production: UTC+1 or UTC+2 if staying fixed for Switzerland.
- Initial RTC value before first NTP sync.
- Wi-Fi credential handling.
- NTP server choice.
- Servo pin and pulse width calibration.
- Whether to persist `last_fired_local_day` across reboot.
