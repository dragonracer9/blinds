# Periodic NTP And DST Design

## Goal

Keep the blinds controller's UTC clock bounded over multi-year operation, improve NTP reliability with fallback servers, and schedule the daily alarm using Europe/Berlin civil time including daylight-saving transitions.

## Scope

In scope:

- Support multiple configured NTP server hostnames.
- Attempt configured NTP servers in order until one succeeds.
- Repeat NTP sync periodically after Wi-Fi and DHCP are up.
- Retry failed NTP sync with a shorter backoff while keeping RTC alarm behavior alive.
- Continue applying NTP corrections by stepping the RTC, not by gradual slew.
- Replace fixed-offset alarm scheduling with Europe/Berlin local civil time rules.
- Keep RTC storage and RTC alarm hardware in UTC.
- Preserve the existing same-local-day alarm guard across NTP corrections.
- Add host tests for NTP server-list validation and Berlin DST alarm calculations.

Out of scope:

- General IANA timezone database support.
- Runtime timezone selection.
- General support for alarms during the Europe/Berlin DST transition gap or repeated hour. The production alarm is 06:00 local, which is outside those transition windows.
- NTP authentication.
- NTP clock discipline or gradual slew.
- Sub-second timekeeping.
- Wi-Fi reconnect hardening beyond what is needed to keep the periodic NTP loop alive after the initial connection.
- Flash persistence of `last_fired_local_day`.
- Removing the bring-up RTC seed.

## Design Summary

The firmware should keep a simple and robust model:

- RTC stores UTC.
- NTP provides authoritative UTC samples.
- Successful NTP samples step the RTC to corrected UTC.
- The alarm scheduler converts UTC to Europe/Berlin local civil time when deciding whether the 06:00 local alarm has fired and when computing the next UTC RTC alarm.

The expected RTC drift is around one second per day. A daily step correction bounds drift tightly enough for blinds without introducing the complexity of a software slew layer. If a daily sync fails, the RTC continues running and the firmware retries NTP with a shorter backoff. A missed NTP sync should not prevent the daily alarm from firing from the current RTC state.

## Configuration

Update `NtpConfig` from one server to a static server list:

```rust
pub struct NtpConfig {
    pub servers: &'static [&'static str],
    pub sync_interval_secs: u64,
    pub retry_interval_secs: u64,
}
```

Initial values:

```rust
ntp: NtpConfig {
    servers: &["pool.ntp.org", "time.google.com", "time.cloudflare.com"],
    sync_interval_secs: 24 * 60 * 60,
    retry_interval_secs: 15 * 60,
}
```

`sync_interval_secs` is used after a successful sync. `retry_interval_secs` is used after all configured servers fail.

Replace the fixed alarm offset with a timezone policy:

```rust
pub enum LocalTimePolicy {
    FixedOffset { minutes: i16 },
    EuropeBerlin,
}

pub struct AlarmConfig {
    pub hour: u8,
    pub minute: u8,
    pub local_time_policy: LocalTimePolicy,
}
```

`FixedOffset` remains useful for tests and possible non-Germany use, but production config should use `EuropeBerlin`.

## Europe/Berlin Rules

Use EU daylight-saving rules:

- Standard time: UTC+1.
- Daylight time: UTC+2.
- DST starts at 01:00 UTC on the last Sunday in March.
- DST ends at 01:00 UTC on the last Sunday in October.

For the current fixed 06:00 alarm, transition ambiguity is not a practical issue because 06:00 local occurs well after the DST transition. The timezone conversion only needs to support unambiguous local alarm times such as 06:00. Still, the offset calculation should be correct around the transition instants:

- Before the March transition instant, Berlin offset is +60 minutes.
- At and after the March transition instant, Berlin offset is +120 minutes.
- Before the October transition instant, Berlin offset is +120 minutes.
- At and after the October transition instant, Berlin offset is +60 minutes.

## Timezone Module

Add a host-testable `src/timezone.rs` module.

Responsibilities:

- Determine the last Sunday of a month.
- Compute Europe/Berlin DST start and end instants in UTC for a year.
- Return the Europe/Berlin offset for a UTC `DateTime`.
- Convert UTC to Europe/Berlin local `DateTime`.
- Convert an unambiguous Europe/Berlin local `DateTime` to UTC for the 06:00 alarm.
- Compute `next_alarm_utc_for_policy(...)`.

API shape:

```rust
pub enum LocalTimePolicy {
    FixedOffset { minutes: i16 },
    EuropeBerlin,
}

pub fn local_from_utc(utc: DateTime, policy: LocalTimePolicy) -> Option<DateTime>;

pub fn utc_from_local(local: DateTime, policy: LocalTimePolicy) -> Option<DateTime>;

pub fn next_alarm_utc_for_policy(
    utc_now: DateTime,
    alarm_hour: u8,
    alarm_minute: u8,
    policy: LocalTimePolicy,
) -> Option<DateTime>;
```

For `FixedOffset`, these delegate to the existing fixed-offset logic. For `EuropeBerlin`, they use the DST transition rules above.

## Alarm Logic

Update `DailyAlarm` so it stores a `LocalTimePolicy` rather than only `utc_offset_minutes`.

Current behavior must be preserved:

- The alarm fires once when local time is at or after the configured local alarm time.
- The alarm does not fire twice on the same local date.
- Forward and backward UTC corrections do not duplicate a same-local-day alarm.
- The next RTC alarm is always scheduled as a UTC `DateTime`.

`handle_alarm_event(...)` should use the same local-time policy for both fire/no-fire decisions and next-alarm scheduling. It should calculate the next alarm before mutating `DailyAlarm` state, so a scheduling failure cannot mark a day as fired without returning an event.

## NTP Fallback And Periodic Sync

Keep `src/ntp.rs` as the SNTP client module.

Add an ARM-only helper:

```rust
pub async fn sync_with_fallback(
    stack: embassy_net::Stack<'_>,
    servers: &[&str],
) -> Result<DateTime, NtpError>;
```

Behavior:

- If the server list is empty, return `NtpError::NoServers`.
- Try each configured server in order.
- For each server, use the existing `sync_once(stack, server)` path with a whole-attempt timeout of 15 seconds.
- Return immediately on first success.
- If all servers fail, return the last error.
- Log each failed server attempt without logging credentials.

Keep `sync_once(...)` available for focused tests and simple use.

In `wifi.rs`, replace the current one-shot NTP attempt with a periodic loop after DHCP:

```text
loop:
  attempt sync_with_fallback(...)
  on success:
    signal UTC to main
    wait sync_interval_secs
  on failure:
    log warning
    wait retry_interval_secs
```

The Wi-Fi and network runner tasks remain alive. The RTC alarm loop in `main.rs` remains independent and continues using the RTC even while NTP fails.

## RTC Correction

Keep the existing RTC correction model in `main.rs`:

- NTP sync events arrive through `time_sync`.
- `main.rs` disables RTC alarm IRQ before touching RTC state.
- Queued or masked RTC alarm events are processed before clearing/rescheduling.
- `main.rs` computes the replacement next alarm from the corrected NTP UTC sample before mutating `DailyAlarm` state or setting RTC.
- Before stepping the RTC, `main.rs` evaluates the daily alarm against the corrected NTP UTC sample. This lets a forward NTP correction fire the current local day's alarm if the old RTC was slow and the corrected time has crossed the configured alarm time.
- `main.rs` steps the RTC to the NTP UTC value.
- `main.rs` schedules the next UTC alarm and re-enables RTC alarm IRQ.

The required algorithmic changes in `main.rs` are replacing calls to fixed-offset `next_alarm_utc(...)` and fixed-offset alarm construction with policy-aware helpers, and checking the corrected NTP UTC sample for a missed same-day alarm before scheduling the replacement RTC alarm.

## Error Handling

Add NTP errors:

```rust
NoServers,
```

If a server attempt exceeds the 15-second whole-attempt timeout, it returns `NtpError::Timeout` and fallback continues with the next configured server. If all servers fail, the periodic sync loop logs a warning and waits `retry_interval_secs`.

If a server succeeds but `main.rs` cannot calculate a next alarm, `main.rs` must leave current RTC/alarm state untouched and re-enable the RTC alarm IRQ as it does today.

If RTC update or alarm scheduling fails after the existing clear boundary, keep the current hard failure behavior: log the error, set `scheduled_alarm_utc = None`, and re-enable RTC alarm IRQ.

## Testing

Host tests:

- Europe/Berlin offset is UTC+1 before DST start.
- Europe/Berlin offset becomes UTC+2 at the March transition instant.
- Europe/Berlin offset is UTC+2 before DST end.
- Europe/Berlin offset becomes UTC+1 at the October transition instant.
- Next 06:00 local alarm before DST start maps to 05:00 UTC.
- Next 06:00 local alarm after DST start maps to 04:00 UTC.
- Next 06:00 local alarm after DST end maps to 05:00 UTC.
- Daily alarm fires once per Berlin local day.
- Forward/backward NTP corrections on the same Berlin local day do not duplicate a fire.
- A forward NTP correction that crosses today's Berlin 06:00 alarm fires the missed alarm once before scheduling tomorrow.
- NTP config rejects an empty server list.

ARM checks:

```bash
cargo build --target thumbv6m-none-eabi
cargo clippy --target thumbv6m-none-eabi -- -D warnings
```

ARM checks require real local Wi-Fi credentials in `.secrets/wifi.toml` because `build.rs` embeds them for firmware builds. If the file is absent, the implementation agent should ask the user to run ARM build, ARM clippy, or hardware verification locally with real credentials and report the output; agents must not create fake credentials.

Hardware verification:

- Firmware joins Wi-Fi and obtains DHCP.
- NTP logs show one configured server succeeding.
- RTC sync logs recur according to `sync_interval_secs` in test builds, or with a temporarily shortened interval during verification.
- RTC next alarm around a summer date is scheduled for 04:00 UTC when local alarm is 06:00 Europe/Berlin.
- RTC next alarm around a winter date is scheduled for 05:00 UTC when local alarm is 06:00 Europe/Berlin.

## Migration Notes

The roadmap should be updated after implementation:

- Remove "no multiple-server fallback".
- Remove "no time zone or daylight-saving support".
- Replace "only one NTP sync is attempted" with periodic daily sync and retry behavior.
- Keep "no slew/gradual correction" as an intentional design choice unless future evidence shows it is needed.
