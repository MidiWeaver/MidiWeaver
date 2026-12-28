# Design overview

## Goals
- DIY, open source, built from scratch.
- Behaviour defined in TOML files, later with Lua scripts in separate files.
- Light web UI, disabled during live use by a button defined in the hardware config.
- Usage priority: stage, then studio, then installation.
- Audience: somewhat technical musicians; documentation must let a non-expert install the system.

## Technology
- Engine and web server in Rust; scripts in Lua; UI in Svelte + TypeScript.
- TOML configuration (`toml_edit` to keep comments).

## Targets
- Reference: Raspberry Pi 3, 4, 5. Minimum: Zero 2 W. Best effort: Pi 2, ARMv6.
- Raspberry Pi OS Lite 64-bit. Goal: under 20 s boot, under 2 ms processing at p99 (excluding transport).

## Setups, routes and patches
Agreed, not implemented. [patches.md](patches.md) explains the format and its reasons. In short:

- Three files: `hardware.toml` (what is connected), `patches/*.toml` (reusable transformations that name no device) and `setup.toml` (routes and scenes), which replaces `patch.toml`.
- A patch declares a contract: typed inputs, outputs and parameters. It contains flows, which chain nodes.
- A route connects inputs to outputs through a patch, `thru` by default. System patches are built in.
- A CC can be named as a control, to feed an input, to set a parameter live, or both.
- Quantities are normalised in the engine and in patches; MIDI scales exist only at the edges. Notes, channels, CC numbers and programs stay integers.
- Scenes are optional; routes outside scenes are always active.

Consequences for the engine:
- With the nodes that exist today, each route becomes at load time one or more of the routes the engine already runs, so fixed parameters cost nothing in the real-time path.
- Notes are counted per holder; with several devices on one input, the holder must include the device.
- Live parameters are new: the engine must keep, for each held key, the settings its note on had.

Steps, each in its own pull request, the format changes needing the maintainer's agreement first:
1. The new format: `setup.toml`, contracts with fixed parameters, system patches, lists.
2. CCs as inputs.
3. Live parameters.
4. Several scenes, with `[controls]` to switch them.

## After v0
- Scene switching by button or Program Change; pot "pickup" mode. The active setup is kept across reboots.
- Inputs and nodes for the value types that v0 only declares (bipolar -1..+1, selector, relative, trigger).
- Richer `filter` rules, such as `except_cc`.
- `[controls]` to combine sources without Lua (`add`, `mul`, `min`, `max`).
- Nodes: transpose, set_channel, scale, offset, invert, clamp, range, curve, quantize, to_pitchbend, to_program, delay, rate_limit, clock (internal and external), arpeggiator, velocity, script. Later: echo, note_length, smooth, lfo, clock_divide, scale-aware chords.
- v1 transports: USB host and DIN. SysEx passed through. MPE and NRPN later.
- Optional Active Sensing per output (`active_sensing = true`, off by default), so that a synthesizer silences itself if the Pi or the cable fails. Deferred until the engine's timing has been measured on a Pi.
- Feedback on LEDs, the Raspberry Pi Sense HAT or an LCD (a "monitor" device). Decided to wait until after v0; the engine publishes its events outside the real-time path so that such a device can subscribe to them.
- Web UI: scene tabs, block flows, CodeMirror editor, live monitor, MIDI learn, validation and rollback. Reachable from an existing network or the Pi's own Wi-Fi.
- Patch sharing, for the files of `patches/`: folder, zip import/export, GitHub.
- Delivery: the `.deb` is built from v0 on; permanent releases on tags and an SD image (`pi-gen`), built on demand, come after v0 has been validated on a real Pi. In the image, the boot partition holds `midiweaver/` config, cloud-init handles user and network.
- Documentation site from `docs/`: shopping list, quick start, tutorials, wiring, troubleshooting, reference.
- A printed circuit board in `hardware/`, once the wiring is validated on a Pi. KiCad schematics, one per component, are there from v0 on. Proposed license for hardware sources: CERN-OHL-S-2.0.
- Later: node graph view, MIDI 2.0, Bluetooth.
