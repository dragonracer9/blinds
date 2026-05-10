# RTC Clock Bring-Up Design

## Scope

This spec covers the first RP2040 RTC integration slice. It proves that firmware can set/read the hardware RTC, convert between the project clock types and Embassy RTC types, compute the next fixed-offset alarm UTC time, and program the RP2040 RTC alarm register.

RTC interrupt delivery, async alarm signaling, Wi-Fi/NTP time sync, and servo PWM are out of scope for this slice.

## Goals

- Add an embedded-only RTC clock wrapper around `embassy_rp::rtc::Rtc`.
- Implement conversions between `clock::DateTime` and `embassy_rp::rtc::DateTime`.
- Implement the existing `clock::Clock` trait for the embedded RTC wrapper.
- Initialize RTC to a known UTC seed time for bring-up.
- Compute the next UTC alarm time using `next_alarm_utc`.
- Program the hardware RTC alarm for the computed UTC date/time.
- Log RTC status over defmt RTT.
- Use a 1 second status log interval in debug builds and 30 seconds in release builds.

## Non-Goals

- No RTC IRQ handler.
- No async alarm event yet.
- No NTP/SNTP time sync.
- No Wi-Fi.
- No servo control.
- No persistent storage.

## Components

### RTC Wrapper

Add `src/rtc_clock.rs` behind embedded-only compilation. It owns a wrapper type around `embassy_rp::rtc::Rtc<'d, embassy_rp::peripherals::RTC>`.

Responsibilities:

- construct the Embassy RTC from the `RTC` peripheral
- convert project `DateTime` into Embassy RTC `DateTime`
- convert Embassy RTC `DateTime` into project `DateTime`
- implement `Clock::now_utc`
- implement `Clock::set_utc`
- expose a `schedule_alarm_utc(DateTime)` method that converts UTC date/time into an exact Embassy `DateTimeFilter`

### Firmware Main

`src/main.rs` initializes the RTC wrapper after `embassy_rp::init`.

Bring-up flow:

```text
initialize RP2040 peripherals
create RTC wrapper
set RTC to seed UTC time: 2026-05-10 05:59:50
read current RTC UTC
compute next alarm UTC for 06:00 with fixed offset 0
program RTC alarm for that exact UTC date/time
loop:
  log current RTC UTC every interval
```

The fixed offset is `0` for this bring-up so the expected alarm is easy to inspect. Later slices will move this to configuration.

### Log Interval

Use compile-time configuration:

```rust
const STATUS_LOG_INTERVAL_SECS: u64 = if cfg!(debug_assertions) { 1 } else { 30 };
```

Debug firmware logs every second for bring-up visibility. Release firmware logs every 30 seconds to avoid excessive logs.

## Error Handling

If RTC initialization, set, read, or alarm scheduling fails, log the error with defmt and continue the heartbeat/status loop where possible.

If the RTC read returns invalid hardware time, `Clock::now_utc` returns `None` and firmware logs that RTC time is unavailable.

## Testing

Host tests must continue to pass with plain:

```bash
cargo test
```

Embedded build must pass:

```bash
cargo build --target thumbv6m-none-eabi
```

Firmware run should show:

```text
rtc seeded utc ...
next alarm utc ...
rtc now utc ...
```

In debug builds, `rtc now utc` appears approximately once per second. In release builds, it appears approximately once every 30 seconds.
