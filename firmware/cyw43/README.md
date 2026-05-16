# CYW43 Firmware Blobs

Firmware blobs for the CYW43439 Wi-Fi chip used on Raspberry Pi Pico WH.

Files:

- `43439A0.bin`
- `43439A0_clm.bin`
- `nvram_rp2040.bin`

Source:

- Repository: https://github.com/embassy-rs/embassy
- Commit: 796d8e6039ddf92db7bebf40506a8367b057e963
- Source directory: `cyw43-firmware/`
- Retrieved: 2026-05-16
- Upstream README provenance: firmware obtained from George Robotics CYW43 driver firmware sources

License:

- Infineon Permissive Binary License, included in this directory.
- Redistribution/provenance was reviewed against the pinned Embassy README before vendoring.

Integrity:

- Downloaded bytes were verified against Git blob object IDs from the pinned Embassy commit before vendoring.
- Repo-local SHA-256 checksums are recorded in `SHA256SUMS`.

These blobs are included in the ARM firmware image with `cyw43::aligned_bytes!`.
