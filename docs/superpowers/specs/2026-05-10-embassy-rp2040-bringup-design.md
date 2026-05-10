# Embassy RP2040 Bring-Up Design

## Scope

This spec covers converting the current Rust project into a minimal Embassy firmware that builds for the Raspberry Pi Pico WH RP2040 target and can be flashed with probe-rs.

Wi-Fi, CYW43439 LED control, RTC peripheral integration, RTC alarm interrupts, NTP, and servo PWM are out of scope for this slice. Those features will build on this firmware baseline later.

## Goals

- Build a `thumbv6m-none-eabi` embedded binary for RP2040.
- Use Embassy as the async runtime.
- Preserve the existing host-testable `clock` library module.
- Configure probe-rs as the embedded runner for RP2040.
- Provide a minimal firmware proof through defmt RTT logging and a one-second async loop.
- Keep the onboard Pico WH LED out of this slice because it is controlled through the CYW43439 Wi-Fi chip, not a direct RP2040 GPIO.

## Non-Goals

- No Wi-Fi or CYW43 driver setup.
- No LED blink requirement.
- No RTC hardware wrapper.
- No RTC alarm interrupt handler.
- No NTP/SNTP time sync.
- No servo PWM.

## Components

### Cargo Configuration

Add `.cargo/config.toml` with:

- `probe-rs run --chip RP2040` as the runner
- embedded-friendly rustflags needed by the selected Embassy/RP2040 stack, including Embassy RP's `link-rp.x` so `.boot2` is placed at the start of flash

Do not set a default Cargo build target. Plain `cargo test` must remain a host test command; embedded builds use explicit `--target thumbv6m-none-eabi`.

Use the working probe-rs flags discovered during bring-up: SWD protocol, 1000 kHz speed, and RTT memory scanning.

### Memory Layout

Add `memory.x` for RP2040 flash and RAM layout. The linker script must match the standard Pico flash/RAM memory map.

### Dependencies

Add the minimal embedded dependencies required for Embassy RP2040 firmware:

- `embassy-rp`
- `embassy-executor`
- `embassy-time`
- `cortex-m`
- `cortex-m-rt`
- `panic-probe`
- `defmt`
- `defmt-rtt`

Use crate features that support RP2040 and defmt logging.

### Firmware Entrypoint

Convert the embedded build of `src/main.rs` to:

- `#![no_std]`
- `#![no_main]`
- Embassy executor entrypoint
- RP2040 peripheral initialization
- defmt boot log
- async loop that logs or waits once per second

The host build may keep a minimal `#[cfg(not(target_arch = "arm"))] fn main() {}` stub so `cargo test --target x86_64-unknown-linux-gnu` continues to compile the binary target while the embedded build remains `no_std`/`no_main`.

### Clock Library

Keep `src/lib.rs` and `src/clock.rs` available for host tests. If embedded compilation needs `clock` to be `no_std` compatible, adjust it without changing the public clock/alarm behavior.

## Data Flow

```text
probe-rs run
  flashes RP2040
  starts firmware

firmware main
  initializes Embassy RP2040 peripherals
  logs boot over RTT
  waits one second repeatedly
```

## Error Handling

Panics use `panic-probe` and report through probe-rs/defmt where supported.

If flashing fails because the probe or board is unavailable, the build step is still useful and the failure should be reported as a hardware connection issue.

Cargo configuration must keep `cargo test` as a host command and use an explicit target for embedded build and run commands.

## Testing

Verification commands:

- `cargo test`
- `cargo build --target thumbv6m-none-eabi`
- `probe-rs run --chip RP2040 target/thumbv6m-none-eabi/debug/blinds`

The first command must continue to run the host clock tests. The second command must prove the firmware compiles for RP2040. The third command proves the board/probe path works when hardware is connected.
