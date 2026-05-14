# RTC IRQ Bridge Handoff

## Current State

The project is an embedded Rust firmware for Raspberry Pi Pico WH / RP2040 using Embassy.

Completed slices:

- Host-testable clock/alarm core in `src/clock.rs`.
- Embassy RP2040 firmware bring-up with probe-rs/defmt RTT.
- Fixed RP2040 boot2 placement by adding Embassy RP's `link-rp.x`.
- Embedded RTC wrapper and RTC alarm register scheduling.

Latest verified commits:

```text
069e794 Fix RTC clock validation and alarm state seeding
9106e4b Add overall project roadmap
6e67b16 Add RTC IRQ bridge handoff
e729e52 Format RTC clock wrapper
e24ad8f Log RTC clock bringup status
bc9295d Add RP2040 RTC clock wrapper
311c54e Add RTC clock bringup plan
70186da Add RTC clock bringup design
93f3654 Fix RP2040 boot2 linker placement
```

The worktree was clean when this handoff was written.

## Verified Commands

The following passed after the RTC bring-up slice:

```bash
cargo fmt --check
cargo test
cargo build --target thumbv6m-none-eabi
cargo clippy --all-targets -- -D warnings
```

As of commit `069e794`, `cargo test` reports 21 passing tests.

Final review subagent also passed:

```text
cargo build
cargo build --target thumbv6m-none-eabi
cargo build --release --target thumbv6m-none-eabi
cargo clippy --target thumbv6m-none-eabi -- -D warnings
```

Firmware run was verified on hardware with:

```bash
cargo run --target thumbv6m-none-eabi
```

Observed RTT output:

```text
blinds firmware boot
rtc seeded utc=2026-5-10 5:59:50
rtc next alarm utc=2026-5-10 6:0:0
rtc now utc=2026-5-10 5:59:51
...
rtc now utc=2026-5-10 6:0:0
```

The probe-rs runner currently uses:

```toml
runner = "probe-rs run --chip RP2040 --protocol swd --speed 1000 --rtt-scan-memory"
```

## Important Files

- `src/clock.rs`
  - `Date`, `Time`, `DateTime`
  - `DailyAlarm`
  - `DailyAlarm::new_with_last_fired(...)` for seeding known/persisted fired state
  - `next_alarm_utc`
  - `Clock` trait
  - `DateTime::from_fixed_offset(...)` guards against `i16::MIN` offset negation

- `src/rtc_clock.rs`
  - ARM-only hardware wrapper around `embassy_rp::rtc::Rtc`
  - `RtcClock::new`
  - `RtcClock::try_set_utc`
  - `RtcClock::schedule_alarm_utc`
  - `Clock` impl for `RtcClock`
  - conversion helpers between project and Embassy RTC date/time types
  - `to_embassy_datetime(...)` validates RP2040 RTC limits, including year `<= 4095`

- `src/main.rs`
  - Embassy firmware entrypoint
  - seeds RTC to `2026-05-10 05:59:50`
  - uses `RtcClock::try_set_utc(...)` and logs seed failure instead of assuming success
  - computes and schedules next RTC alarm at `06:00`
  - logs current RTC time
  - debug log interval: 1 second
  - release log interval: 30 seconds

## Next Slice

The next intended slice is the RTC interrupt bridge:

Goal:

- Convert the scheduled RTC alarm from a register-only proof into an async firmware event.
- Handle `RTC_IRQ`.
- Clear the RTC interrupt.
- Signal an Embassy async task.
- On signal, run the existing `DailyAlarm::check`.
- Log `alarm fired` exactly once for the fixed-offset local day.
- Reschedule the next RTC alarm after handling the event.

Do not add Wi-Fi, NTP, servo PWM, or CYW43 LED in this slice.

## Suggested Design Direction

Use a small ARM-only IRQ bridge module rather than putting ISR state directly in `main.rs`.

Likely structure:

```text
src/rtc_alarm.rs
  static SIGNAL: Signal<CriticalSectionRawMutex, ()>
  bind_interrupts or interrupt handler for RTC_IRQ
  async wait_for_alarm()
```

Open question for the future agent:

- Decide whether to use Embassy's `bind_interrupts!` pattern if available for RTC, or a `#[interrupt] fn RTC_IRQ()` handler from `embassy_rp`.
- Confirm from `embassy-rp` 0.3.1 APIs how to clear RTC IRQ safely. `Rtc::clear_interrupt()` currently calls `disable_alarm()`, so if used from a task after the IRQ, reschedule immediately afterward.

Potential flow:

```text
main:
  init rtc
  seed rtc
  create DailyAlarm(6, 0, offset), or DailyAlarm::new_with_last_fired(...) if persisted state exists
  schedule next_alarm_utc
  spawn/log or wait task

RTC_IRQ:
  signal RTC alarm event

alarm task:
  wait for signal
  clear RTC interrupt
  read now_utc
  DailyAlarm::check(now)
  if Fire: log alarm fired
  compute next_alarm_utc
  schedule_alarm_utc(next)
```

Risk:

- The current `RtcClock` owns the `Rtc`, and `Rtc::clear_interrupt()` requires mutable access. The interrupt handler should avoid taking ownership of the RTC wrapper. Prefer ISR only signals; the async task owns and mutates `RtcClock`.
- Confirm whether the RTC interrupt keeps refiring until cleared. If yes, ISR may repeatedly signal until the task clears it. This is acceptable for bring-up if `Signal` coalesces events, but the task must clear quickly.
- `Clock::set_utc(...)` remains best-effort because the trait returns `()`. Use `RtcClock::try_set_utc(...)` in firmware paths that need reliable error reporting.
- `DailyAlarm::new_with_last_fired(...)` seeds in-memory fired state only. There is still no persistence storage.

## Verification For Next Slice

Required host-side:

```bash
cargo fmt --check
cargo test
cargo build --target thumbv6m-none-eabi
cargo clippy --all-targets -- -D warnings
```

Expected host tests: 21 passed.

Required hardware run:

```bash
cargo run --target thumbv6m-none-eabi
```

Expected hardware output after next slice:

```text
rtc seeded utc=2026-5-10 5:59:50
rtc next alarm utc=2026-5-10 6:0:0
rtc alarm irq
alarm fired utc=2026-5-10 6:0:0
rtc next alarm utc=2026-5-11 6:0:0
```

The exact seconds may differ slightly depending on when the async task handles the signal.
