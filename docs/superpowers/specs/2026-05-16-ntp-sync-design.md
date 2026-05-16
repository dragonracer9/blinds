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

Keep RTC ownership in `main.rs`. `main.rs` receives optional NTP sync events, updates the RTC, recalculates the next daily alarm, schedules it, and re-enables the RTC alarm interrupt.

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

## NTP Details

SNTP request:

- 48 bytes.
- Byte 0 set to `0x23`:
  - LI = 0
  - VN = 4
  - Mode = 3 client
- Other bytes zero.

SNTP response validation:

- Packet length must be at least 48 bytes.
- Mode must be server (`4`) or broadcast (`5`).
- Stratum must be nonzero.
- Transmit timestamp seconds field must be greater than or equal to the Unix epoch offset.

Time conversion:

- NTP epoch starts at `1900-01-01T00:00:00Z`.
- Unix epoch starts at `1970-01-01T00:00:00Z`.
- Offset is `2_208_988_800` seconds.
- Fractional timestamp bits are ignored in this slice.

`DateTime` conversion should support dates representable by the existing RTC path. The initial implementation only needs seconds precision.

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

Increase `StackResources` if needed after enabling DNS and adding a UDP socket. The current stack uses `StackResources<3>`; DNS adds internal resources behind the feature, and the NTP UDP socket needs one socket slot.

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
9. `main.rs` receives the NTP UTC event, sets RTC, recalculates the next alarm, schedules it, and re-enables the RTC alarm IRQ.
10. The RTC alarm loop continues as before.

Failure flow:

- DNS failure, UDP send failure, timeout, invalid packet, or invalid timestamp logs an NTP failure.
- The Wi-Fi task stays alive.
- The RTC alarm loop keeps using the current RTC time.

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

- `build_request_sets_client_mode_and_version`
- `parse_response_rejects_short_packet`
- `parse_response_rejects_zero_stratum`
- `parse_response_extracts_unix_epoch`
- `unix_timestamp_to_datetime_handles_epoch`
- `unix_timestamp_to_datetime_handles_leap_day`
- `unix_timestamp_to_datetime_rejects_out_of_range`

Embedded checks:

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
pub enum NtpError {
    Dns,
    NoIpv4Address,
    UdpBind,
    UdpSend,
    UdpReceive,
    Timeout,
    InvalidPacket,
    InvalidTimestamp,
}
```

The ARM client maps Embassy/UDP/DNS errors into this enum. The current slice logs the error and does not retry until a later periodic-sync slice.

## Later Work

- Periodic sync using `CONFIG.ntp.sync_interval_secs`.
- Retry with backoff on NTP failure.
- Multiple configured NTP servers.
- Re-sync after Wi-Fi reconnect.
- Remove the debug RTC seed once NTP is reliable enough for normal boot.
