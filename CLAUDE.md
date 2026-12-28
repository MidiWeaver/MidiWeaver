# MidiWeaver: instructions for Claude Code

Read `docs/spec-v0.md` before writing code. `docs/design.md` gives the long-term direction; do not implement anything from it that is outside v0.

## Language
Code, comments, commits and documentation are in English. The maintainer may talk to you in French; answer in French.

## Architecture
Cargo workspace:
- `crates/core`: configuration loading, events, values, nodes, routing, note tracking. No ALSA, no Pi dependency, no hardware I/O. It may read configuration files. Time and hardware I/O are injected.
- `crates/io`: ALSA MIDI (`midir`), SPI and I2C via Linux interfaces (`spidev`, `i2c-dev`, `gpiochip`). Never access Broadcom registers directly (must work on Pi 5).
- `crates/engine`: the `midiweaver` binary.

## Rules
- The real-time path does no disk access, no network wait and no blocking log.
- Never edit an expected result in `tests/scenarios/` to make a test pass. If you think one is wrong, stop and ask.
- Ask before changing CI workflows, adding a dependency, or changing the TOML format.
- Dependencies must be GPL-3.0 compatible. Do not adopt a release published less than 14 days ago.
- Do not copy code from other projects.
- Never claim something works on hardware unless the maintainer has tested it.

## Commands
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo deny check`

Work in small steps, each with tests and its own commit.
