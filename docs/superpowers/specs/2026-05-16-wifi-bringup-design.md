# Wi-Fi Bring-Up Design

## Goal

Add Raspberry Pi Pico WH / CYW43439 Wi-Fi bring-up to the firmware.

This slice proves that the firmware can initialize the CYW43 chip, join a configured access point, acquire DHCP configuration, and keep running alongside the existing RTC alarm loop.

## Scope

In scope:

- Add CYW43 and Embassy networking dependencies needed for Pico W Wi-Fi.
- Add CYW43 firmware/blob inclusion.
- Add build-time Wi-Fi credentials from an ignored local secrets file.
- Initialize the Pico WH CYW43 bus using RP2040 PIO and DMA.
- Spawn required CYW43 and embassy-net runner tasks.
- Join one configured Wi-Fi network in station mode.
- Retry failed joins with throttled defmt logs.
- Wait for link and DHCP configuration.
- Log successful Wi-Fi connection and acquired IPv4 config.
- Preserve current RTC alarm behavior.

Out of scope:

- NTP/SNTP time sync.
- TCP/UDP application sockets.
- HTTP server/client behavior.
- Servo PWM.
- Credential persistence or flash storage.
- Runtime credential parsing.
- Wi-Fi scanning UI or network selection.
- Access point mode.
- Advanced reconnect policy after a successful connection drops.
- Power optimization beyond the default power-management setting chosen for bring-up.

## Credentials

Credentials come from an ignored local TOML file:

- `.secrets/wifi.toml`

Expected file shape:

```toml
ssid = "network"
password = "password"
```

A committed `.secrets/wifi.toml.example` provides placeholder values. The real `.secrets/wifi.toml` file is ignored by git.

Host builds and tests do not require this file.

ARM firmware builds require `.secrets/wifi.toml`. A build script checks `CARGO_CFG_TARGET_ARCH`. When the target arch is `arm`, a missing file or invalid credentials fail the build with a clear message.

The build script validates:

- SSID is 1..=32 bytes.
- Password is an 8..=63 byte ASCII WPA passphrase.
- Credentials do not contain newlines or TOML escapes.

Precomputed 64-character hex PSKs are out of scope for this bring-up slice. The implementation joins with `JoinOptions::new(WIFI_PASSWORD.as_bytes())`, which treats the value as a passphrase.

The build script emits generated Rust constants into `OUT_DIR`, and firmware includes them with `include!(concat!(env!("OUT_DIR"), "/wifi_credentials.rs"))`. Credentials are still compiled into the firmware image and remain in local build artifacts under `target/`. This is acceptable for bring-up and avoids committing secrets or exposing real passwords through shell history, process environments, or Cargo build-script directives. Real-credential artifacts must not be published or attached to issues, and can be removed with `cargo clean` after hardware verification.

## Dependencies

Add ARM-only dependencies for:

- `cyw43`
- `cyw43-pio`
- `embassy-net`
- `embedded-io-async` only if socket diagnostics become necessary during bring-up
- `static_cell`

The implementation should choose crate versions compatible with the existing Embassy stack in `Cargo.toml`. The design target is the current Embassy CYW43 architecture documented by Embassy: `cyw43` supports Pico W / CYW43439, station mode joins, embassy-net integration, RP2040 PIO transport, IRQ-based device events, and Pico W LED GPIO support.

## Firmware Blobs

The CYW43 driver needs firmware, CLM, and NVRAM blobs:

- `43439A0.bin`
- `43439A0_clm.bin`
- `nvram_rp2040.bin`

Preferred first implementation: add blobs under a committed `firmware/cyw43/` directory and include them with `cyw43::aligned_bytes!`.

If blob licensing or repository size becomes a problem during implementation, stop and ask before switching to externally flashed blob addresses.

## Architecture

Add ARM-only `src/wifi.rs`.

Responsibilities:

- Own Wi-Fi bring-up code and CYW43-specific setup.
- Define the `bind_interrupts!` block for the PIO interrupt needed by CYW43.
- Define `cyw43_task`.
- Define `net_task`.
- Expose one async entrypoint for firmware, for example:

```rust
pub async fn run_wifi(spawner: Spawner, peripherals: WifiPeripherals) -> !
```

`WifiPeripherals` should contain only the RP2040 peripherals needed by Wi-Fi:

- `PIN_23` CYW43 power
- `PIN_24` CYW43 data
- `PIN_25` CYW43 chip select
- `PIN_29` CYW43 clock
- `PIO0`
- DMA channel peripheral(s) required by the resolved `cyw43-pio` API, initially `DMA_CH0`

The exact type names should follow `embassy_rp::peripherals`.

Do not require a local `DMA_IRQ_0` binding unless the resolved Embassy RP / `cyw43-pio` API requires it. In the planned implementation, DMA interrupt handling remains owned by `embassy-rp`.

`main.rs` remains the owner of board initialization and RTC alarm behavior. It passes the Wi-Fi peripherals into the Wi-Fi task and keeps the RTC alarm loop independent.

## Data Flow

Startup:

1. `main.rs` initializes RP2040 peripherals.
2. RTC clock and alarm setup runs as it does today.
3. `main.rs` spawns a Wi-Fi task.
4. Wi-Fi task initializes CYW43 PIO transport and firmware.
5. Wi-Fi task spawns the CYW43 runner.
6. Wi-Fi task creates an embassy-net stack with DHCPv4.
7. Wi-Fi task spawns the network runner.
8. Wi-Fi task attempts station join with generated `WIFI_SSID` and `WIFI_PASSWORD` constants.
9. On join failure, it logs the error and waits before retrying.
10. On join success, it waits for link up and DHCP config.
11. It logs acquired IPv4 config.
12. It stays alive and periodically reports connected state or waits forever until a later reconnect slice.

RTC alarm flow stays unchanged:

```text
RTC alarm IRQ
  -> rtc alarm signal
  -> DailyAlarm::check
  -> log alarm fired
  -> schedule next RTC alarm
```

## Logging

Required logs:

- `wifi init`
- `wifi joining`
- `wifi join failed`
- `wifi link up`
- `wifi waiting dhcp`
- `wifi connected ip=...`

Keep existing RTC logs.

Do not log the Wi-Fi password.

The SSID may be logged because it is not treated as a secret in this project. If the implementation can avoid logging it without reducing diagnostics, prefer not logging it.

## Retry Behavior

Before first successful connection:

- Attempt join in a loop.
- Log each failure.
- Wait a fixed short delay, initially 5 seconds, before retry.

After successful DHCP:

- Keep Wi-Fi and network runners alive.
- Do not implement full reconnect policy in this slice.
- If a simple link-down log is easy without adding policy complexity, it may be included. Automatic reconnection after drop is deferred.

## Tests

Host tests:

- Existing host tests must keep passing without `.secrets/wifi.toml`.
- Add tests for any new pure helper code, such as credential config wrappers, only if such helpers are introduced.

Embedded build:

- `cargo build --target thumbv6m-none-eabi` without `.secrets/wifi.toml` should fail clearly only for ARM firmware if the build includes Wi-Fi.
- With `.secrets/wifi.toml` present, embedded build should pass:

```bash
cargo build --target thumbv6m-none-eabi
```

Hardware run:

```bash
cargo run --target thumbv6m-none-eabi
```

Expected RTT key lines:

```text
blinds firmware boot
rtc seeded utc=...
rtc next alarm utc=...
wifi init
wifi joining
wifi link up
wifi waiting dhcp
wifi connected ip=...
rtc alarm irq
alarm fired utc=...
rtc next alarm utc=...
```

## Error Handling

Missing credentials:

- Host tests and host checks continue to work.
- ARM firmware build fails with a clear build-script panic message naming the missing `.secrets/wifi.toml` file or invalid credential field.

Join failure:

- Log the error.
- Sleep 5 seconds.
- Retry forever.

DHCP wait:

- Wait indefinitely in this slice.
- If DHCP never completes, RTC alarm loop must continue running.

CYW43 init failure:

- The CYW43 APIs used for bring-up are async initialization calls. If any future API returns recoverable init errors, log and retry initialization. If it panics internally, that remains a bring-up failure.

## Verification

Required before merge:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

Embedded build without credentials should produce the intended missing-credential failure for ARM target.

Embedded build and hardware run with credentials must pass.

After any real-credential hardware run, verify the real `.secrets/wifi.toml` remains ignored and untracked. Treat the flashed firmware, generated `wifi_credentials.rs`, ELF/debug output, and any derived firmware images as containing the Wi-Fi password.

## Later Work

NTP/SNTP sync is the next slice after Wi-Fi bring-up. It should use the network stack established here, query configured NTP, update the RTC, and reschedule the RTC alarm after successful corrections.

Reconnect hardening, credential storage, and power optimization should remain separate later slices.

## References

- Embassy `cyw43` documentation: https://docs.embassy.dev/cyw43/0.7.0/default/index.html
- Embassy Pico W Wi-Fi TCP server example: https://github.com/embassy-rs/embassy/blob/main/examples/rp/src/bin/wifi_tcp_server.rs
