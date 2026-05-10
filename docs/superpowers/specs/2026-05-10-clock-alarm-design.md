# Clock and Daily Alarm Design

## Scope

This spec covers the clock and daily alarm layer for an embedded Rust firmware targeting a Raspberry Pi Pico WH. The board is a 2022 Pico WH, so the microcontroller target is RP2040 with CYW43439 Wi-Fi.

Servo PWM, blind movement sequencing, Wi-Fi credentials, and network time retrieval are out of scope for this first layer. Those features consume or update the clock/alarm layer through explicit interfaces.

## Goals

- Keep the RP2040 RTC set to UTC.
- Evaluate the 06:00 alarm using a fixed UTC offset, not daylight-saving rules.
- Use the RP2040 RTC alarm interrupt to schedule the next daily alarm event.
- Fire the alarm at most once per fixed-offset local day.
- Keep the alarm decision logic independent from hardware so it can be tested on the host before running on the Pico.
- Allow later half-hourly UTC correction from Wi-Fi/NTP without changing the alarm API.

## Non-Goals

- No automatic timezone or daylight-saving-time handling.
- No servo movement behavior in this layer.
- No Wi-Fi implementation in this layer.
- No persistent storage design beyond the in-memory daily fire guard.

## Time Model

The RTC stores UTC date/time. Network time sync, when added later, will retrieve UTC and update the RTC directly.

The daily alarm converts UTC to fixed-offset local time only for decision-making:

```text
fixed_local_time = utc_time + utc_offset_minutes
```

For Switzerland, a fixed offset means choosing either UTC+1 year-round or UTC+2 year-round. The alarm will be one hour away from civil local time during the part of the year that uses the other offset.

## Components

### Clock Interface

The clock interface hides the hardware RTC from the alarm decision logic.

```text
now_utc() -> DateTime
set_utc(DateTime)
```

The initial implementation will use a host fake for unit tests. The embedded implementation will wrap the RP2040 RTC peripheral.

### RTC Alarm Scheduler

The RTC alarm scheduler is the embedded layer that programs the RP2040 RTC alarm interrupt. It does not decide whether the blind action should run; it only arranges for firmware to wake or receive an interrupt at the next candidate alarm time.

Responsibilities:

- compute the next fixed-offset local 06:00 from the current UTC time
- convert that candidate time back to UTC
- program the RP2040 RTC alarm for that UTC date/time
- clear/acknowledge the RTC alarm interrupt when it fires
- reschedule the next alarm after boot, after each alarm interrupt, and after each successful NTP correction

The scheduler must be updated after NTP changes the RTC because a time correction can make the previously programmed RTC alarm too early, too late, or already stale.

### Daily Alarm

The daily alarm owns the alarm configuration and the "already fired today" guard.

Configuration:

- `alarm_hour = 6`
- `alarm_minute = 0`
- `utc_offset_minutes`

State:

- `last_fired_local_day`

Decision:

```text
check(utc_now) -> Idle | Fire
```

The alarm fires when fixed-offset local time is at or after 06:00 and `last_fired_local_day` is not the current fixed-offset local day. When it fires, it records the current local day.

## Data Flow

```text
boot
  read UTC from clock
  program RTC alarm for next fixed-offset local 06:00

RTC alarm interrupt
  clear RTC alarm interrupt
  read UTC from clock
  pass UTC to daily alarm
  if daily alarm returns Fire:
    publish alarm event
  program RTC alarm for next fixed-offset local 06:00
```

Later:

```text
30-minute sync task
  connect Wi-Fi
  retrieve UTC from NTP/SNTP
  set RTC UTC
  program RTC alarm for next fixed-offset local 06:00
```

Correcting the RTC must not trigger duplicate alarm events because the alarm state is keyed by fixed-offset local day. The scheduler may move the hardware RTC alarm after a correction, but the daily alarm guard remains the authority on whether the blind action fires.

## Error Handling

If the RTC is not initialized or contains invalid time, the clock layer reports that no valid time is available and the alarm check does not fire.

If NTP sync fails later, the firmware continues using the current RTC time and retries at the next sync interval.

If an NTP correction moves time backward before 06:00 after the alarm has already fired, the daily guard prevents a second fire on the same fixed-offset local day.

If the RTC alarm interrupt fires late because the device was busy or asleep, the daily alarm still fires as long as the fixed-offset local time is at or after 06:00 and the current local day has not fired.

## Testing

Host unit tests must cover:

- no fire before 06:00 fixed local time
- fire at exactly 06:00
- fire after 06:00 if the loop was asleep or delayed
- no duplicate fire on the same fixed-offset local day
- fire again on the next fixed-offset local day
- UTC offset conversion across UTC midnight
- backward and forward time corrections after a fire
- next RTC alarm UTC calculation before and after fixed-offset local 06:00
- next RTC alarm UTC calculation across UTC midnight

Embedded tests are deferred until the firmware runtime, RTC wrapper, and RTC alarm interrupt handler exist.
