# NTP Sync Design

## Goal

Add network time synchronization after Wi-Fi bring-up so the firmware can set the RTC from NTP and reschedule the daily alarm from the corrected UTC time.

This slice proves that the Wi-Fi stack can be reused for a UDP application protocol while keeping RTC ownership in `main.rs`.

## Scope

In scope:

- Add the `embassy-net` DNS feature so configured NTP hostnames can be resolved after DHCP.
- Add pure NTP packet parsing and Unix timestamp conversion helpers with host tests.
- Add an ARM-only async NTP client that sends one SNTP request over UDP and waits for one response.
- Run NTP sync after Wi-Fi link and DHCP are up.
- Send successful UTC sync results from the Wi-Fi/NTP task back to `main.rs`.
- Let `main.rs` own RTC updates and daily alarm rescheduling.
- Log NTP success and failure without stopping the RTC alarm loop.

Out of scope:

- Periodic NTP resync after first success.
- Multiple NTP servers or fallback pools.
- NTP authentication.
- Slew/gradual clock correction.
- Timezone lookup or daylight-saving handling.
- Persisting last sync time.
- Reconnect hardening after Wi-Fi drops.

## Architecture

Add a small `src/ntp.rs` module.

Host-testable responsibilities:

- Build a minimal 48-byte SNTP client request.
- Parse a 48-byte SNTP response.
- Convert NTP seconds to Unix seconds.
- Convert Unix seconds to the project `DateTime`.

ARM-only responsibilities:

- Resolve `CONFIG.ntp.server` with `Stack::dns_query(..., DnsQueryType::A)`.
- Create an `embassy_net::udp::UdpSocket`.
- Bind a local UDP port.
- Send one SNTP request to remote port 123.
- Wait for a response with a fixed timeout.
- Return the parsed UTC `DateTime`.

Keep Wi-Fi setup in `src/wifi.rs`. After DHCP succeeds, `wifi::run` calls the NTP client. On success, it signals the synced UTC time to `main.rs`. On failure, it logs the failure and leaves the existing RTC seed/alarm schedule running.

Keep RTC ownership in `main.rs`. `main.rs` receives optional NTP sync events, first processes any already-queued RTC alarm event through the normal alarm state machine, then calculates the next alarm from the NTP UTC value before touching RTC alarm hardware. If that calculation succeeds, `main.rs` updates the RTC, schedules the already-validated next daily alarm, and re-enables the RTC alarm interrupt.

Treat NTP time correction as an RTC alarm reschedule critical section, but do not discard a queued or masked RTC alarm notification until it has been classified. Before changing the RTC from NTP, `main.rs` disables the RTC IRQ, checks the RTC alarm signal with a nonblocking take, and handles any queued alarm notification with the same `handle_alarm_event(&mut alarm, now, ...)` path used by the normal RTC alarm branch. It then computes the replacement next alarm from the NTP UTC value and checks whether the alarm became due while `RTC_IRQ` was masked before clearing the RTC peripheral interrupt. It checks again immediately after clearing and before resetting the async signal, so a rollover between the pre-clear sample and the clear is still routed through the alarm state machine. Only after pending or masked real alarm work is processed and the replacement alarm time is known may the NTP branch reset alarm state for the reschedule. After setting the corrected UTC time and scheduling the next alarm, it resets the async alarm signal again before re-enabling the IRQ, but it must not clear the RTC peripheral interrupt after scheduling because the RTC driver clears by disabling the active alarm. This prevents stale notifications caused by the reschedule from being processed later without dropping a real alarm that arrived, or became due, before the NTP sync branch reset the signal, and avoids clearing the existing hardware alarm for an NTP value that cannot produce a replacement schedule.

## Communication

Use a one-slot `embassy_sync::signal::Signal<CriticalSectionRawMutex, DateTime>` in a new ARM-only module, for example `src/time_sync.rs`.

API shape:

```rust
pub fn signal_ntp_utc(utc: DateTime);
pub async fn wait_ntp_utc() -> DateTime;
```

`wifi::run` calls `signal_ntp_utc(utc)` after successful NTP sync.

`main.rs` waits for either:

- RTC alarm IRQ, or
- NTP UTC sync event, or
- periodic status timeout.

Because the signal holds only the latest value, repeated future syncs can overwrite older unprocessed sync events. That is acceptable for this slice.

The existing RTC alarm IRQ signal also remains one-slot. Add small `rtc_alarm` helpers to disable the IRQ, reset the queued alarm signal while `main.rs` is deliberately rescheduling the RTC alarm after NTP sync, and nonblockingly take a queued alarm signal before the NTP branch clears it. Normal RTC alarm handling continues to wait on the alarm signal and route alarm events through the existing daily alarm state machine.

## NTP Details

SNTP request:

- 48 bytes.
- Byte 0 set to `0x23`:
  - LI = 0
  - VN = 4
  - Mode = 3 client
- Bytes 40..48 set to a nonzero client nonce in the transmit timestamp field.
- Other bytes zero.

The client nonce does not need to be a correct local NTP timestamp before sync. It is used to correlate the one response to the one request. Derive it from a monotonic value available at query time, such as `embassy_time::Instant`, and ensure it is not all zero.

SNTP response validation:

- Packet length must be at least 48 bytes.
- Leap indicator must not be unsynchronized (`LI = 3`).
- Mode must be server (`4`). Broadcast mode is rejected because this slice performs a unicast query.
- Stratum must be nonzero.
- Originate timestamp bytes 24..32 must exactly match the request nonce sent in bytes 40..48.
- UDP response endpoint must match the selected server IP address and remote port 123.
- Transmit timestamp seconds field must be greater than or equal to the Unix epoch offset.

Time conversion:

- NTP epoch starts at `1900-01-01T00:00:00Z`.
- Unix epoch starts at `1970-01-01T00:00:00Z`.
- Offset is `2_208_988_800` seconds.
- Fractional timestamp bits are ignored in this slice.

`DateTime` conversion should support dates representable by the existing RTC path, currently years 1 through 4095. The initial implementation only needs seconds precision.

## Configuration

Use existing config:

```rust
CONFIG.ntp.server = "pool.ntp.org"
CONFIG.ntp.sync_interval_secs = 30 * 60
```

The sync interval remains unused in this slice except as a documented later extension point. First-sync-only behavior is intentional.

Enable the `dns` feature on `embassy-net`:

```toml
embassy-net = { version = "0.6", features = ["defmt", "dhcpv4", "dns", "medium-ethernet", "tcp", "udp"] }
```

Increase `StackResources` from `3` to `4` when adding NTP. The intended socket budget is DHCP, DNS, the one-shot NTP UDP socket, and one spare slot for near-term network work.

Use 128 bytes for the NTP UDP receive socket buffer and for the `recv_from` destination slice. The SNTP header is 48 bytes, and the parser only consumes the first received datagram bytes it needs, but receiving into 128 bytes avoids rejecting modestly larger responses with extension fields or a MAC while keeping the async client's retained stack footprint smaller than a 512-byte buffer.

## Data Flow

Startup:

1. `main.rs` initializes peripherals.
2. `main.rs` seeds RTC with the existing debug seed and schedules the first alarm.
3. `main.rs` enables the RTC alarm IRQ.
4. `main.rs` spawns Wi-Fi.
5. Wi-Fi initializes CYW43, joins the AP, and waits for DHCP.
6. Wi-Fi logs the DHCP config.
7. Wi-Fi performs one NTP sync.
8. On NTP success, Wi-Fi signals UTC to `main.rs`.
9. `main.rs` receives the NTP UTC event.
10. `main.rs` disables the RTC alarm IRQ.
11. `main.rs` nonblockingly takes any queued RTC alarm signal.
12. If an RTC alarm signal was queued, `main.rs` processes it with the same alarm event helper used by the normal RTC alarm branch, then disables the RTC alarm IRQ again before continuing.
13. `main.rs` calculates the replacement next alarm from the NTP UTC value. If calculation fails, it logs an error, re-enables the RTC alarm IRQ, and leaves the current RTC/alarm state untouched.
14. `main.rs` checks whether the alarm became due while `RTC_IRQ` was masked. If it did, `main.rs` processes it with the same alarm event helper used by the normal RTC alarm branch, then disables the RTC alarm IRQ again before continuing.
15. `main.rs` clears the RTC peripheral interrupt.
16. `main.rs` checks again whether the alarm became due before the clear completed. If it did, `main.rs` processes it with the same alarm event helper used by the normal RTC alarm branch, then disables the RTC alarm IRQ again before continuing.
17. `main.rs` resets any queued RTC alarm signal that may now be stale from the reschedule boundary.
18. `main.rs` sets RTC from NTP UTC and schedules the already-calculated next alarm.
19. `main.rs` resets the queued RTC alarm signal again and re-enables the RTC alarm IRQ. It does not clear the RTC peripheral interrupt after scheduling the new alarm.
20. The RTC alarm loop continues as before, with RTC alarm events still handled through the existing daily alarm state machine.

Failure flow:

- DNS failure, UDP send failure, timeout, invalid packet, or invalid timestamp logs an NTP failure.
- The Wi-Fi task stays alive.
- The RTC alarm loop keeps using the current RTC time.
- If replacement alarm calculation fails after `main.rs` disables the RTC alarm IRQ but before it clears the RTC peripheral interrupt, it logs the failure, re-enables the IRQ, and leaves the RTC/alarm hardware state otherwise untouched.
- If RTC update or alarm scheduling fails after `main.rs` has disabled the RTC alarm IRQ and cleared the peripheral interrupt, it logs a hard RTC alarm reschedule failure and re-enables the IRQ, but the previous hardware alarm must not be assumed intact because clearing the RTC interrupt can disable the alarm. Hardware verification should treat this as a failure unless a later recovery path installs a new alarm.

## Logging

Required logs:

- `ntp resolving`
- `ntp querying`
- `ntp synced utc=...`
- `ntp sync failed`
- `rtc synced from ntp utc=...`
- `rtc next alarm utc=...`

Do not log Wi-Fi credentials.

## Tests

Host tests:

- `build_request_sets_client_mode_version_and_nonce`
- `build_request_rejects_zero_nonce`
- `parse_response_rejects_short_packet`
- `parse_response_rejects_unsynchronized_li`
- `parse_response_rejects_broadcast_mode`
- `parse_response_rejects_zero_stratum`
- `parse_response_rejects_mismatched_originate_timestamp`
- `parse_response_extracts_unix_epoch`
- `parse_response_rejects_pre_unix_timestamp`
- `unix_timestamp_to_datetime_handles_epoch`
- `unix_timestamp_to_datetime_handles_leap_day`
- `unix_timestamp_to_datetime_handles_year_2100`
- `unix_timestamp_to_datetime_rejects_out_of_range`

Embedded checks:

ARM firmware builds require a local `.secrets/wifi.toml` because `build.rs` generates Wi-Fi credential constants for `target_arch = "arm"`. The file must contain double-quoted `ssid` and `password` values and must not be committed.

```bash
cargo build --target thumbv6m-none-eabi
cargo clippy --target thumbv6m-none-eabi -- -D warnings
```

Hardware run expected RTT lines:

```text
wifi connected ip=...
ntp resolving
ntp querying
ntp synced utc=...
rtc synced from ntp utc=...
rtc next alarm utc=...
```

## Error Handling

Represent NTP errors with a small enum:

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(target_arch = "arm", derive(defmt::Format))]
pub enum NtpError {
    Dns,
    NoIpv4Address,
    UdpBind,
    UdpSend,
    UdpReceive,
    Timeout,
    InvalidPacket,
    InvalidTimestamp,
    UnexpectedServer,
}
```

The ARM client maps Embassy/UDP/DNS errors and response endpoint mismatches into this enum. The current slice logs the error and does not retry until a later periodic-sync slice.

## Later Work

- Periodic sync using `CONFIG.ntp.sync_interval_secs`.
- Retry with backoff on NTP failure.
- Multiple configured NTP servers.
- Re-sync after Wi-Fi reconnect.
- Remove the debug RTC seed once NTP is reliable enough for normal boot.
