# Embassy RP2040 Bring-Up Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Convert the project into a minimal Embassy firmware that builds for the Pico WH RP2040 target and can run through probe-rs while preserving host clock tests.

**Architecture:** Keep `src/clock.rs` as the reusable library logic and make it `no_std` compatible. Add embedded Cargo configuration, RP2040 memory layout, and Embassy dependencies. Replace the desktop placeholder binary with a `no_std` Embassy entrypoint that initializes RP2040 peripherals and emits defmt RTT heartbeat logs once per second.

**Tech Stack:** Rust 2024, `thumbv6m-none-eabi`, Embassy RP (`embassy-rp`), Embassy executor/time, `cortex-m-rt`, `defmt`, `defmt-rtt`, `panic-probe`, probe-rs.

---

## File Structure

- Modify `Cargo.toml`: add embedded dependencies and profiles.
- Create `.cargo/config.toml`: target/runner/rustflags for RP2040.
- Create `memory.x`: RP2040 flash/RAM memory map.
- Modify `src/lib.rs`: make the library `no_std` outside tests.
- Modify `src/main.rs`: replace host placeholder with Embassy firmware entrypoint.

---

### Task 1: Add Embedded Cargo Configuration

**Files:**
- Modify: `Cargo.toml`
- Create: `.cargo/config.toml`
- Create: `memory.x`

- [ ] **Step 1: Add embedded dependencies and profiles**

Replace `Cargo.toml` with:

```toml
[package]
name = "blinds"
version = "0.1.0"
edition = "2024"

[dependencies]
cortex-m = "0.7"
cortex-m-rt = "0.7"
defmt = "0.3"
defmt-rtt = "0.4"
embassy-executor = { version = "0.7", features = ["arch-cortex-m", "executor-thread", "defmt"] }
embassy-rp = { version = "0.3", features = ["defmt", "time-driver", "critical-section-impl"] }
embassy-time = { version = "0.4", features = ["defmt"] }
panic-probe = { version = "0.3", features = ["print-defmt"] }

[profile.dev]
debug = 2
opt-level = "z"

[profile.release]
debug = 2
lto = true
opt-level = "z"
```

- [ ] **Step 2: Add Cargo target and runner config**

Create `.cargo/config.toml`:

```toml
[build]
target = "thumbv6m-none-eabi"

[target.thumbv6m-none-eabi]
runner = "probe-rs run --chip RP2040"
rustflags = [
  "-C", "link-arg=-Tlink.x",
  "-C", "link-arg=-Tdefmt.x",
]

[env]
DEFMT_LOG = "info"
```

- [ ] **Step 3: Add RP2040 memory map**

Create `memory.x`:

```ld
MEMORY {
  BOOT2 : ORIGIN = 0x10000000, LENGTH = 0x100
  FLASH : ORIGIN = 0x10000100, LENGTH = 2048K - 0x100
  RAM   : ORIGIN = 0x20000000, LENGTH = 264K
}
```

- [ ] **Step 4: Fetch/build dependencies**

Run:

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: FAIL because `src/main.rs` is still a host `std` program and `src/lib.rs` is not yet `no_std`. Dependency resolution should succeed unless network access is unavailable.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock .cargo/config.toml memory.x
git commit -m "Add RP2040 Embassy build configuration"
```

---

### Task 2: Make the Library no_std-Compatible

**Files:**
- Modify: `src/lib.rs`
- Verify: `src/clock.rs`

- [ ] **Step 1: Update library crate attributes**

Replace `src/lib.rs` with:

```rust
#![cfg_attr(not(test), no_std)]

pub mod clock;
```

- [ ] **Step 2: Verify host tests still pass**

Run:

```bash
cargo test --target x86_64-unknown-linux-gnu
```

Expected: PASS, 19 clock tests.

- [ ] **Step 3: Verify embedded library compilation reaches the binary error**

Run:

```bash
cargo build --lib --target thumbv6m-none-eabi
```

Expected: PASS. If this fails due to `std` usage in `src/clock.rs`, remove that usage while preserving public behavior and rerun host tests.

- [ ] **Step 4: Commit**

```bash
git add src/lib.rs src/clock.rs
git commit -m "Make clock library no_std compatible"
```

---

### Task 3: Add Minimal Embassy Firmware Entrypoint

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Replace host main with Embassy firmware**

Replace `src/main.rs` with:

```rust
#![cfg_attr(target_arch = "arm", no_std)]
#![cfg_attr(target_arch = "arm", no_main)]

#[cfg(target_arch = "arm")]
use defmt::info;
#[cfg(target_arch = "arm")]
use defmt_rtt as _;
#[cfg(target_arch = "arm")]
use embassy_executor::Spawner;
#[cfg(target_arch = "arm")]
use embassy_time::{Duration, Timer};
#[cfg(target_arch = "arm")]
use panic_probe as _;

#[cfg(target_arch = "arm")]
#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let _peripherals = embassy_rp::init(Default::default());

    info!("blinds firmware boot");

    loop {
        info!("heartbeat");
        Timer::after(Duration::from_secs(1)).await;
    }
}

#[cfg(not(target_arch = "arm"))]
fn main() {}
```

- [ ] **Step 2: Build embedded binary**

Run:

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: PASS and produce `target/thumbv6m-none-eabi/debug/blinds`.

- [ ] **Step 3: Verify host tests still pass**

Run:

```bash
cargo test --target x86_64-unknown-linux-gnu
```

Expected: PASS, 19 clock tests.

- [ ] **Step 4: Commit**

```bash
git add src/main.rs
git commit -m "Add minimal Embassy firmware entrypoint"
```

---

### Task 4: Flash and Run with probe-rs

**Files:**
- No source files expected.

- [ ] **Step 1: Run firmware on RP2040**

Run:

```bash
probe-rs run --chip RP2040 target/thumbv6m-none-eabi/debug/blinds
```

Expected: probe-rs flashes and starts the board. RTT output should show:

```text
blinds firmware boot
heartbeat
```

The heartbeat should repeat once per second.

- [ ] **Step 2: If probe-rs cannot connect, capture the exact error**

Do not change code for a connection error. Record the error text and verify the build still succeeds:

```bash
cargo build --target thumbv6m-none-eabi
```

- [ ] **Step 3: Commit only if files changed**

If no files changed, do not commit.

If a small config fix was needed:

```bash
git add .cargo/config.toml Cargo.toml Cargo.lock src/main.rs memory.x
git commit -m "Fix probe-rs firmware run configuration"
```

---

### Task 5: Final Verification

**Files:**
- No source files expected unless formatting changes.

- [ ] **Step 1: Run formatting**

```bash
cargo fmt --check
```

Expected: PASS.

- [ ] **Step 2: Run host tests**

```bash
cargo test --target x86_64-unknown-linux-gnu
```

Expected: PASS, 19 clock tests.

- [ ] **Step 3: Run embedded build**

```bash
cargo build --target thumbv6m-none-eabi
```

Expected: PASS.

- [ ] **Step 4: Run clippy for host tests**

```bash
cargo clippy --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
```

Expected: PASS.

- [ ] **Step 5: Check git status**

```bash
git status --short
```

Expected: no output.

---

## Completion Criteria

- Host clock tests still pass.
- Embedded firmware builds for `thumbv6m-none-eabi`.
- probe-rs run either succeeds on the connected Pico WH or reports a hardware/probe connection error without source changes.
- The firmware uses Embassy and defmt RTT.
- No Wi-Fi, CYW43 LED, RTC wrapper, RTC alarm interrupt, NTP, or servo PWM code is added in this slice.
