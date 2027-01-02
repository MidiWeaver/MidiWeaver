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
   - [Web UI](#web-ui) gives its architecture and its steps.
5. **Installation.**
   - Permanent releases on tags and an SD image (`pi-gen`), built on demand, once v0 has been validated on a real Pi. In the image, the boot partition holds `midiweaver/` config, cloud-init handles user and network. The `.deb` is built from v0 on.
   - Documentation site from `docs/`, made by mdBook and published by GitHub Pages: shopping list, quick start, tutorials, wiring, troubleshooting, reference. Done.

## After v1
- [CV and gate inputs](#cv-and-gate).
- Lua scripts, and a script node.
- Feedback on LEDs, the Raspberry Pi Sense HAT or an LCD (a "monitor" device). The engine publishes its events outside the real-time path so that such a device can subscribe to them.
- [MPE](#mpe), and NRPN.
- Optional Active Sensing per output (`active_sensing = true`, off by default), so that a synthesizer silences itself if the Pi or the cable fails. Deferred until the engine's timing has been measured on a Pi.
- Patch sharing, for the files of `patches/`: folder, zip import/export, GitHub.
- A printed circuit board in `hardware/`, once the wiring is validated on a Pi. KiCad schematics, one per component, are there from v0 on. Hardware sources are licensed under CERN-OHL-S-2.0.
- Other nodes: see [Ideas for nodes](#ideas-for-nodes).
- Node graph view, MIDI 2.0, pairing a [Bluetooth device](hardware/bluetooth-midi.md) from the web page.

## Web UI
Decided in December 2026.

```text
browser ──WebSocket──> midiweaver web ──Unix socket──> midiweaver run ──> MIDI
                             │                               │
                             └── writes the TOML files ──────┘ reads them
```

**Two processes.** `midiweaver run` stays the engine, without network code. `midiweaver web <dir>` is another command, with its own system service, off by default and with a low priority. The engine is the backend and always runs: the service of the page starts it, and never stops it. If the UI fails, the music goes on; if the configuration is wrong, the UI is still there to correct it.

**The engine.**
- It listens on a Unix socket, one JSON object per line: state, scene, panic, reload, the live values, what is plugged in, what comes from it, and the free pins that close. The MCP server uses it too.
- *Reload* prepares the new configuration away from the real-time thread, then swaps it. Held notes are released; the scene, the positions of the controls and the clock are kept. If `hardware.toml` has changed, the devices are opened again.
- For the live values, the real-time thread fills in the last value of each control in a table prepared for it, only when someone asks. The UI does so about 20 times per second. Those of the nodes are not asked of the engine: `midiweaver web` tries the patch that is being edited by itself, without the devices, so the engine has nothing more to do.
- As a service without a valid configuration, it waits for one instead of stopping.

**The files stay the reference.**
- TOML is only read and written in Rust, with `toml_edit`, which keeps the comments. The browser sends its draft and receives the errors and the text of the files.
- *Apply* checks, keeps the previous version in `history/`, writes, then reloads. If that fails, the previous version comes back. A power cut leaves the old or the new version, never a mixture.
- If a file has changed since the draft was started, the UI says so and does not overwrite it.

**MIDI learn.** The engine looks for the devices and listens to them, whether the configuration uses them or not, and even while it waits for a right one. It also finds the free pins of the Pi where a contact closes, and lets go of them before it opens the pins of a configuration. In the engine, a thread with the lowest priority does all this, and only while a page wants it. `midiweaver web` asks it through the socket: it opens no device and no pin, and its service cannot.

**The rules are in Rust, once.** Which port a device is, which message can become a control, and what an endless encoder sends: the engine, `midiweaver monitor` and the page must agree. The page sends the devices of its draft to `midiweaver web`, which says which ports they are. The engine does not know the drafts.

**Access.** On the local network, with a code asked once per browser, shown by a command on the Pi. Requests from other sites are refused. There is no HTTPS: someone on the same Wi-Fi could read the code, so a public Wi-Fi is not safe.

**Languages.** One JSON file each, in `web/src/languages`: adding a file adds the language. The browser only loads the one that it shows, completed with English when the page is built, and writes the numbers, the lists and the plurals itself. The errors of the engine stay in English.

**Dependencies.** `tungstenite`, `httparse` and `toml_edit`; Svelte and CodeMirror; for development, Vite, TypeScript, svelte-check, Vitest and Playwright. The UI is in `web/` and the package installs it next to the binary, so `cargo build` does not need Node.

Steps, each in its own pull request:
1. Done. The socket of the engine, with state, scene and panic.
2. Done. Reload without stopping.
3. Done. Writing TOML with its comments, history and rollback.
4. Done. `midiweaver web`: access, scene tabs, setup and live values, read-only. The latency remains to be measured on a Pi with the UI open and closed.
5. Done. Devices, and MIDI learn. Finding the pins of what is wired remains to be tried on a Pi.
6. Done. The patch editor, with a trial of the draft. The page can make it heard: it receives the messages with their time, not a sound, and plays them itself. So the Pi has almost nothing more to do, and what comes before and after the patch stays together.
7. Done. Changing the setup, the scenes and the settings. Sending the messages of a scene without starting it, and starting the clock from the page, need new commands of the engine: later, if they are missed.
8. Done. The text editor, and locking the UI during live use. The lock is in `midiweaver web`, for every browser, and not only in the page. A page asks for it, or the switch of `live`, whose state the engine gives with the live values. It is not kept on the disk.

## Ideas for nodes
From a comparison with Bitwig, Ableton Live, mididings and Midihub (December 2026). Nothing is decided: the names are provisional, and each node is designed before it is written. v1 needs none of them. They are in the order in which they seem most useful.

**1. Fill gaps.** Done, with the names and the settings of [Nodes](nodes/README.md). Small, and they make the other nodes more useful.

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

## MPE
With MPE, each note has its own channel, and so its own pitch bend, pressure and slide (CC 74). One more channel, the *manager*, carries what all the notes share, such as the pedal. A channel is then a note, and no longer an instrument. This is a direction, not a specification: nothing is written or tested, and the syntax is to be designed.

**What should already work**, from reading the code: messages go through a flow unchanged and in order as long as no node changes the channel, held notes are counted by channel and note, and `transpose`, `scale`, `velocity` and `chord` keep the channel.

**What does not:**

| Case | Problem |
|---|---|
| two sources merged, on an output or in a `midi` signal | two notes can get the same channel, and the bend of one moves the other |
| `set_channel` | every expression ends up on one channel |
| `split`, `filter` | the note is dropped, but not its bend nor its pressure |
| controls of `hardware.toml` | they read one channel, so not the slide of any note |
| `to_cc`, `to_pitchbend` | a value does not know which note it comes from |
| range of the bend | 48 semitones each way by default for a note, often 2 on an ordinary synthesizer |
| DIN output | about 1,000 messages per second: a few expressive fingers can fill it |

**How:**
1. **Devices say that they use MPE** in `hardware.toml`, for inputs and outputs, with the zone, the number of channels and the range of the bend.
2. **Flows keep today's messages.** The channel identifies the note. `split` and `filter` also drop the expression of the notes that they drop.
3. **Each MPE output gives the notes their channels.** A new note gets a free one, preferably the one silent for the longest time, and its expression follows it. This expression must leave before the note: the engine keeps the last values of each input channel. A `midi` signal does the same, to merge without collisions.
4. **An ordinary output** receives everything on one channel, with the bend of the last note, converted to its range.
5. **When it is plugged in, and when a scene starts**, a synthesizer receives the MPE configuration and the range of the bend.

The engine already records which key started which note, which is what the expression needs to follow. The steps of an `arpeggiator` are the exception: they lose this link, and must keep it.

**What to keep in mind before that:**
- The value given by a `from_` node should keep the channel of its note, so that `from_aftertouch`, `curve`, `to_cc` works for each note. This holds for the nodes without memory. Calculations with several inputs, `smooth`, parameters and signals that carry a value follow the last note played.
- `distribute` and the choice of the channels are the same mechanism. It would also serve CV and gate outputs.

**Order:** try a Roli Block straight through, then the inputs, the choice of the channels, and the conversion for ordinary synthesizers.

## CV and gate
Modular synthesizers speak in voltages. A **CV** is a voltage that varies, often a pitch at 1 V per octave; some older Korg and Yamaha instruments use Hz per volt instead. A **gate** is on as long as the key is held, and a **trigger** is a short pulse. One CV and one gate carry one note at a time.

This is a direction, from a study of December 2026. The circuits below are drawn, but nobody has built, simulated or measured them. In a patch, a gate is an `on_off`, and a CV a `unipolar` or a `bipolar`.

### The circuits
They are independent: build one or both. **MidiWeaver does not support them yet**: their connection guides come with the support.

| | CV input | Gate input |
|---|---|---|
| Accepts | 0 to 5 V | 5 to 10 V |
| Gives | 0 to 3.21 V, on channel 7 of an MCP3008 | GPIO27 (pin 13), low while the gate is on |
| Schematic | [KiCad](../hardware/cv-input/cv-input.kicad_sch), [PDF](../hardware/cv-input/cv-input.pdf) | [KiCad](../hardware/gate-input/gate-input.kicad_sch), [PDF](../hardware/gate-input/gate-input.pdf) |
| Breadboard | [SVG](../hardware/cv-input/cv-input-breadboard.svg) | [SVG](../hardware/gate-input/gate-input-breadboard.svg) |

**CV.** R5 and R6 divide the voltage: 5 V × 180 / (100 + 180) = 3.21 V. D2 and D3 limit what is above 3.3 V or below 0 V. One half of the MCP6002 follows the voltage, so that the MCP3008 does not disturb it. The other half is not used.

**Gate.** Q1 connects GPIO27 to ground while the gate is on, from about 1 V by calculation. D4 protects it from negative voltages.

| Part | Reference | Colours (5 %) |
|---|---|---|
| U1 | MCP3008-I/P, DIP-16 | |
| U4 | MCP6002-I/P, DIP-8 | |
| Q1 | 2N3904, TO-92 | |
| D2, D3 | BAT85 | |
| D4 | 1N4148 | |
| R5, R9 | 100 kΩ | brown, black, yellow, gold |
| R6 | 180 kΩ | brown, grey, yellow, gold |
| R7 | 1 kΩ | brown, black, red, gold |
| R8 | 47 kΩ | yellow, violet, orange, gold |
| R10 | 10 kΩ | brown, black, orange, gold |
| C1, C4 | 100 nF, ceramic | |
| J4, J5 | 3.5 mm mono sockets | |

### In the engine
**What should already work**, from reading the code:
- The gate circuit looks like a switch to ground, so an input of type `switch` reads it. A change is reported at once. The next one waits for `debounce_ms`, 10 ms by default, which makes a trigger longer; a gate does not bounce, so it can be 0.
- An input of type `adc` reads the CV as a `unipolar`, for a CC or a parameter.

**What is missing:**
- **The scale.** 5 V gives 0.97, not 1. The voltages of 0 and of 1 must be settings, and also correct the tolerance of the parts.
- **Notes.** A node must turn a pitch into a note, *0 V note* + 12 × volts, and the rest into a pitch bend. It needs the note of 0 V, and what to do when the pitch changes while the gate is on: bend, or start a new note.
- **The order of the two.** A gate can arrive before the new pitch is read, because the MCP3008 is read every 2 ms. The note must wait for a reading made after the gate, about 1 ms later. This delay is to be measured.

In the other direction, a gate would be a note on and off, and other CVs the velocity, a CC or the aftertouch. No output circuit has been studied. Sharing several notes between several outputs is the work of [`distribute`](#ideas-for-nodes).

### Limits and open points
- **Precision.** One step of the MCP3008 is about 5 mV at the input, or 6 cents. The default `deadband` of 4 steps is then 24 cents: too much for a pitch. The MCP3208, with 12 bits, would give steps of 1.5 cents.
- **Errors to measure:** the leakage of D2 and D3 through R5 and R6, and the output of the MCP6002, which does not quite reach 0 V.
- **Range.** Neither negative voltages nor 0 to 8 V: they need another divider, or a stage that shifts the voltage.
- **Channel 7** is also the last potentiometer of the [MCP3008 guide](hardware/mcp3008.md): one or the other.
- **Pulses.** A clock of pulses could set the tempo. Nothing is designed.

**Order:** build the circuits on a breadboard, and measure the outputs before connecting them to the MCP3008 or to GPIO27, also with too high a voltage. Then the gate, the CV as a value, and the pitch.

## Open questions
- **14-bit CCs.** MIDI pairs each CC from 0 to 31 with the one 32 numbers higher, which adds 7 bits of precision. Nothing is decided: neither whether to support them, nor how. Many devices use CCs 33 to 63 for other settings, so a pair can never be assumed. In the engine these values are already a single number from 0 to 1, so only the inputs and the outputs would change. The bank, CC 0 and 32, is a separate case that is already handled: it is a number, and needs both parts.
