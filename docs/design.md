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
Implemented. [Concepts](concepts.md) explains the format and its reasons. In short:

- Three files: `hardware.toml` (what is connected), `patches/*.toml` (reusable transformations that name no device) and `setup.toml` (routes and scenes).
- A patch declares a contract: typed inputs, outputs and parameters. It contains flows, which chain nodes.
- A route connects inputs to outputs through a patch, `thru` by default. System patches are built in.
- A CC can be named as a control, to feed an input, to set a parameter live, or both.
- Quantities are normalised in the engine and in patches; MIDI scales exist only at the edges. Notes, channels, CC numbers and programs stay integers.
- Scenes are optional; routes outside scenes are always active.

Consequences for the engine:
- With the nodes that exist today, each route becomes at load time one flow per pair of devices, so fixed parameters cost nothing in the real-time path.
- A held key is released through the notes it started, which the engine records, and not through the nodes, whose settings may have changed.

Steps, each in its own pull request, the format changes needing the maintainer's agreement first:
1. Done. The new format: `setup.toml`, contracts with fixed parameters, system patches, lists.
2. Done. CCs as inputs, then pitch bend, aftertouch and program changes.
3. Done. Live parameters.
4. Done. Several scenes, with `[controls]` to switch them.

## Towards v1
v0 is written. It is done once the examples run on a real Pi with no stuck note, and the latency has been measured ([pi-test.md](pi-test.md)).

The goal of v1: a musician installs MidiWeaver and uses it on stage without writing TOML or using a terminal. In this order:

0. **Test tools**, which also help to finish v0. Done.
   - Commands: `midiweaver monitor` prints what the inputs receive, `midiweaver send` sends a message.
   - `midiweaver mcp`: an MCP server, so that an assistant can guide a test or write a configuration. It is a thin layer over the commands and `check`. It runs over SSH and opens no network port. It is never part of the real-time path, and is not meant to run during a concert.
1. **Stage.**
   - Sending settings when a scene starts, such as a program for the synthesizer. Done.
   - Keeping the active scene across reboots. Done.
   - Starting by itself when the Pi starts, with a system service. Done.
   - Pot "pickup" mode, so that a value does not jump. Done.
   - Encoders, of MIDI controllers or wired to the Pi, on its own pins or on an MCP23017; switches on its own pins. Done.
2. **DIN input**, with its schematic and guide. Done.
3. **Time.**
   - Flows that end in a parameter, so that a control goes through nodes before it changes a setting. Done.
   - Durations, which have no natural maximum and so do not fit in 0..1, with the nodes `to_duration` and `delay`. Done.
   - Tempo, fixed or measured from the clock of a device, and durations written as note values. Done.
   - Sending the clock, with a button for Start and Stop, and a tempo set by a knob. Done.
   - Node `arpeggiator`: steps, orders, octaves, gate, swing, hold and rhythms (hits spread over a number of steps). Done.
   - Node `envelope`, from a key or a button to a CC, a pitch bend, an aftertouch or a parameter. Done.
   - Node `lfo`, running all the time or started by a key, to the same destinations. Done.
   - Signals: named places inside a patch, where flows arrive and from which others leave. For values, to add an envelope and an LFO to a knob, and for MIDI messages, so that several flows share the notes of one arpeggio, even a random one: done.
4. **Web UI.**
   - Scene tabs, block flows, CodeMirror editor, live monitor, MIDI learn, validation and rollback. Reachable from an existing network or the Pi's own Wi-Fi.
   - Control of the running engine, such as applying a configuration or changing the scene. The MCP server then uses it too.
5. **Installation.**
   - Permanent releases on tags and an SD image (`pi-gen`), built on demand, once v0 has been validated on a real Pi. In the image, the boot partition holds `midiweaver/` config, cloud-init handles user and network. The `.deb` is built from v0 on.
   - Documentation site from `docs/`: shopping list, quick start, tutorials, wiring, troubleshooting, reference.

## After v1
- CV and gate inputs. A gate is an `on_off`, a CV a `unipolar` or a `bipolar`. The voltages of modular systems must be brought within what the Pi accepts.
- Lua scripts, and a script node.
- Feedback on LEDs, the Raspberry Pi Sense HAT or an LCD (a "monitor" device). The engine publishes its events outside the real-time path so that such a device can subscribe to them.
- MPE and NRPN.
- Optional Active Sensing per output (`active_sensing = true`, off by default), so that a synthesizer silences itself if the Pi or the cable fails. Deferred until the engine's timing has been measured on a Pi.
- Patch sharing, for the files of `patches/`: folder, zip import/export, GitHub.
- A printed circuit board in `hardware/`, once the wiring is validated on a Pi. KiCad schematics, one per component, are there from v0 on. Hardware sources are licensed under CERN-OHL-S-2.0.
- Other nodes: see [Ideas for nodes](#ideas-for-nodes).
- Node graph view, MIDI 2.0, Bluetooth.

## Ideas for nodes
From a comparison with Bitwig, Ableton Live, mididings and Midihub (December 2026). Nothing is decided: the names are provisional, and each node is designed before it is written. v1 needs none of them. They are in the order in which they seem most useful.

**1. Fill gaps.** Small, and they make the other nodes more useful. To be written shortly before or after the web UI.

| Node | Does | For example |
|---|---|---|
| `from_velocity`, `from_note`, `from_cc`, `from_pitchbend`, `from_aftertouch` | the reverse of the `to_` nodes: take a value out of MIDI messages | the filter opens with strong or high notes; the modulation wheel moves another CC |
| `to_on_off` | on above a threshold, off below, with a margin. After `min`, `max` or a reversed `range`, it also gives *and*, *or* and *not* | an expression pedal pushed to its end starts an effect |
| `to_selector` | a value chooses a position, or each press goes to the next one | one footswitch goes through the sounds |
| `smooth` | makes a value glide | a knob that does not jump |
| `steps` | brings a value to regular steps | an LFO like a staircase |

**2. Play on stage.** All but `echo` and `map_notes` need to know which keys are held, so they can share this part.

| Node | Does | For example |
|---|---|---|
| `voices` | limits the number of notes, and keeps the last, the lowest or the highest | a bass that follows the lowest note of the chords |
| `latch` | a note goes on after its key, until the next one or a second press | a drone without holding a key |
| `note_length` | a fixed length, or a start when the key goes up | short pads that play long sounds |
| `distribute` | gives each note the next channel of a list | chords on two monophonic synthesizers |
| `echo` | several repeats, softer and transposed. With a time that gets shorter, a bounce | one flow instead of one per repeat |
| `map_notes` | a table from note to note | the pads of a keyboard on the layout of a drum machine |

`split` could also keep the notes played softly or hard.

**3. Create.**

| Node | Does |
|---|---|
| `strum` | spreads a chord as on a guitar, up or down |
| `harmonize` | adds a third or a fifth that stays in the scale |
| `chance` | lets some notes pass, at random |
| `humanize` | varies the force and the time of the notes a little |
| `quantize` | holds each note back until the next beat |
| `sequence` | reads a list of values in time with the clock |

`humanize` and `quantize` can only make notes later: a note played live cannot come earlier.

**4. Adapt to devices.**

| Node | Does |
|---|---|
| `sustain` | turns the pedal into longer notes, for synthesizers that ignore CC 64 |
| `clock_divide` | a slower clock |
| `rate_limit` | keeps a DIN output from being flooded: it carries about 1,000 messages per second |
| `release_velocity` | changes the velocity of the note offs. It waits for a real need |

**No new node is needed** to repeat a held note (`arpeggiator` with `order = "chord"`), to fade from one sound to another (`curve`), for a tremolo (`lfo`) or for a fixed velocity (`velocity`). Very particular effects are for Lua scripts.

## Open questions
- **14-bit CCs.** MIDI pairs each CC from 0 to 31 with the one 32 numbers higher, which adds 7 bits of precision. Nothing is decided: neither whether to support them, nor how. Many devices use CCs 33 to 63 for other settings, so a pair can never be assumed. In the engine these values are already a single number from 0 to 1, so only the inputs and the outputs would change. The bank, CC 0 and 32, is a separate case that is already handled: it is a number, and needs both parts.
