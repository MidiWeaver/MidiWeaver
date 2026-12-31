# v0 specification

## Scope
A command-line engine reading `hardware.toml`, `setup.toml` and the patches it uses. No web UI or Lua.

Nine use cases (see `examples/`):

0. Pass-through: one MIDI input to one output, unchanged and in order.
1. Merge a keyboard and a CC controller into one MIDI channel.
2. Generate MIDI events from potentiometers (MCP3008), switches and encoders (GPIO, MCP23017).
3. One-finger chords.
4. Use the knobs and buttons of a MIDI controller like wired ones.
5. Change a setting while playing, such as the kind of chord.
6. Change scenes with buttons or a knob.
7. Calculate one value from several controls.
8. Split a keyboard into zones.

## Delivery
CI builds an ARM64 `.deb` for every pull request and every commit on `main`, kept 30 days. It targets Raspberry Pi OS 64-bit, Bookworm or later. The package holds the binary and the examples.

## Command line
- `midiweaver check <dir>`: validate the configuration, report file, line and reason. Warnings do not make it invalid; `run` prints them too.
- `midiweaver run <dir>`: run. `--log-events` prints events outside the real-time path. `--for <seconds>`, also for `monitor`, stops after that time.
- `midiweaver ports`: list MIDI ports.
- `midiweaver monitor [<dir>]`: print what every MIDI device sends, or what the inputs of `hardware.toml` receive, without routing. With a folder, it ends with the noise of the potentiometers, the bounces of the switches and the clicks of the encoders.
- `midiweaver send <to> <message> <numbers>`: send one message; a note is released after half a second.
- `midiweaver latency <send to> <receive from>`: send 1000 probe messages to a port and time their return on another, to measure the engine through a loopback ([pi-test.md](pi-test.md)).
- `midiweaver mcp <dir>`: an MCP server on the standard input and output. Its tools run the commands above in separate processes, and read and write the files of `<dir>`, keeping the previous versions ([assistant.md](guides/assistant.md)).
- SIGUSR1 triggers panic.

An unknown key, node or input name is an error.

## hardware.toml
`[inputs.<name>]` with `type`:
- `midi`: `device`, a case-insensitive part of the ALSA port name (without its `client:port` numbers). Optional `usb_id` ("vendor:product"), `usb_serial` and `usb_path`, which `midiweaver ports` prints; every key given must match. A port whose whole name equals `device` wins over partial matches. If several ports still match, it is an error that lists them.
- `midi_din`: a DIN socket wired to a serial port at 31250 baud. Optional `port`, the name of the port in `/dev` (default `ttyAMA0`). Two inputs cannot use the same one; an input and an output can. A device that sends Active Sensing, then nothing for 330 ms, is treated as unplugged. A SysEx longer than 1 MiB is dropped.
- `adc`: `chip = "mcp3008"`, `bus = "spi0.0"`, `channel` 0..7, optional `deadband` (raw units, default 4), optional `as`: `unipolar` (default) or `selector`, optional `pickup` (default `false`), refused for a `selector`.
- `cc`: one CC of a MIDI input. `source` (the name of a `midi` or `midi_din` input), `channel`, `cc`, optional `as`: `unipolar`, `bipolar`, `on_off` or `selector`. Its default depends on the CC ([midi-messages.md](reference/midi-messages.md#control-changes)); a few CCs have none and need `as`. Optional `pickup` (default `false`), refused for `on_off` and `selector`. An encoder that sends movements has `right` and `left`, the values received for one click each way (1 and 127, 65 and 63, or 1 and 65, in either order), and optional `steps` 1..1000 (default 64), refused for a `selector`; it cannot be `on_off` nor have `pickup`. The CC also remains in the messages of its source, unless it is `exclusive`.
- `toggle` (default `false`) for a `cc`, a `note` or a `switch` that is `on_off`: it changes state at each press and gives nothing at a release. What reads it starts from the value of the parameter that it sets, or off. For scenes, `[selectors]` and `play`, each press counts, as without `toggle`. An error for another type.
- `note`: one note of a MIDI input, such as a pad. `source`, `channel`, `note`, optional `as`: `on_off` (default) or `unipolar`, which is the velocity. With `unipolar`, optional `release`: `keep` (default), the release gives nothing, or `zero`, it gives 0. The note also remains in the messages of its source, unless it is `exclusive`.
- `pitchbend`, `aftertouch` (channel pressure) and `program`: another message of a MIDI input, with the same `source`, `channel` and `as` ([hardware.toml](reference/hardware-toml.md#type--pitchbend-aftertouch-or-program)). A program is the position itself.
- `exclusive` (default `false`) for a `cc`, a `note`, a `pitchbend`, an `aftertouch` or a `program`: no route that reads the whole device receives this message on this channel, whatever the scene and whether or not the control is used. For a `note`, this covers note on, note off and polyphonic pressure. All the controls that read the message still receive it.
- `switch`: `pin`, optional `debounce_ms` (default 10).
- `encoder`: `pins`, the contact that closes first to the right, then the other; optional `clicks_per_pulse` 1 (default), 2 or 4; optional `as`: `unipolar` (default), `bipolar` or `selector`; optional `steps`, as for a `cc`.

The pins of a `switch` or an `encoder` are GPIO2..GPIO27 of the Pi, or, with `chip = "mcp23017"`, GPA0..GPA6 or GPB0..GPB6. The chip also needs `bus = "i2c-1"`, optional `address` (default 0x20) and `interrupt` GPIO0..GPIO27 (the Pi GPIO wired to INTA, which also signals port B). All inputs of a chip share the same `interrupt`; two chips cannot. Active low with internal pull-up. A pin used twice is an error, and so is a GPIO that the SPI bus, the I2C bus or the serial port of the same file takes, when its place does not depend on the Pi.

`[outputs.<name>]` with `type`:
- `midi`: `device` and the same optional keys as `midi` inputs.
- `midi_din`: a DIN socket wired to a serial port at 31250 baud. Optional `port`, the name of the port in `/dev` (default `ttyAMA0`). Two outputs cannot use the same one.

Every input and output accepts an optional `icon`, for a user interface; the engine ignores it. [hardware.toml](reference/hardware-toml.md#icons) lists the names. An unknown one gives a warning.

Optional `panic = "<switch name>"` at top level.

Optional `locked = true` or `false` (default) at top level, for a user interface: what is wired to the Pi cannot be changed there. The engine ignores it.

## setup.toml
`[[routes]]` connects devices through a patch. [Concepts](concepts.md) explains the model. Keys:
- `use`: the name of a patch, `thru` by default.
- `inputs` and `outputs`: a table from each input or output of the patch to a name of `hardware.toml`, or to a list of names without duplicates.
- `from` replaces `inputs` when the patch has a single input; `to` replaces `outputs` when it has a single output.
- `params`: values for the parameters of the patch. For a `unipolar`, `bipolar`, `on_off` or `selector` parameter, the name of an input makes it follow that input, which must have this type (an `on_off` input also gives 0 or 1 to a `unipolar` parameter).

`[selectors]` groups buttons: `<name> = { <input> = <position>, ... }`. Each input is `on_off`; positions are 0..127, may have gaps, and may be shared by several inputs. The group is a `selector`, and its name can be used wherever `setup.toml` takes the name of a `selector` input. It cannot be the name of an input, and a group cannot contain another. A position beyond those of the patch, or of `scenes`, is an error. A group that is never used gives a warning.

Routes can also belong to a scene, `[[scenes.<scene>.routes]]`; `start = "<scene>"` is then required and names the first scene. With `resume = true` (default `false`), the engine starts with the last active scene instead, if it still exists. `resume` without scenes gives a warning. Routes outside scenes are always active and run first, then those of the active scene, each group in file order; within a route, flows run in file order. Each flow receives its own copy of each event.

`[[send]]` and `[[scenes.<scene>.send]]` give settings for a device: `to` (an output or a list without duplicates), `channel`, and at least one of `bank` (0..16383 or a pair, as in `to_program`), `program` 0..127 and `cc`, a table from CC numbers to values. A value has the default type of its CC as an input: `unipolar` 0..1, `bipolar` -1..1, `on_off` a boolean or 0..1. A CC without a default type is an error, and so are CC 0 and 32, which `bank` sends. A scene needs a route or a `send`.

`[controls]` has one optional key, `scene`, in one of two forms:
- `{ <scene> = "<input>", ... }`: each input is `on_off` and selects its scene when it turns on. An input cannot select two scenes.
- `{ from = "<input>", scenes = ["<scene>", ...] }`: the input is a `selector`; `scenes` gives the scene of each position, 2 to 128 of them, with repeats allowed.

`from` and `scenes` cannot be names of scenes. A scene that is neither `start` nor selected by a control gives a warning.

`[clock]` gives the tempo: `tempo`, required, a duration with a unit, from 200 ms (300 bpm) to 3 s (20 bpm), which is that of a beat; and optional keys:
- `from`: a MIDI input whose clock is followed. Without it, the clock is that of the engine.
- `to`: an output or a list without duplicates, which receive the clock.
- `play`: an `on_off` input that sends Start and Stop in turn each time it turns on. An error with `from`, and a warning without `to`.

`tempo` can also be `{ from = "<input>", out = [first, last], default = <tempo> }`, all required, with a `unipolar` input: the beat is first × (last / first) ^ value, rounded to a whole number of bpm and limited to `out`. An error with `from`.

`[clock]` is required when a connected flow uses a note value. It gives a warning when none does and there is no `to`.

## patches/&lt;name&gt;.toml
A patch name contains letters, digits, `-` and `_`. `thru`, `set_channel`, `to_cc` and `to_note` are built in, and a file with one of these names is an error. Only the patches that a route uses are read.

- `[inputs]`, which a patch may leave out if no flow has a `from`: `<name> = "<type>"` or `{ type = "<type>", optional = true }`. `unipolar` and `bipolar` are the numeric types. Types: `midi`, `unipolar` (also accepts `on_off`, read as 0 or 1), `bipolar`, `on_off` (such as a switch), and `selector`, which must have `positions`, 2..128.
- `[outputs]`: the same, with the type `midi` only.
- `[params]`: `<name> = { type = "<type>", default = <value> }`. Types: `unipolar` 0..1, `bipolar` -1..1, `on_off`, `true` or `false`, `channel` 1..16, `note` and `cc` 0..127, `semitones` -127..127, `intervals`, `bank` (0..16383, or a pair of 0..127, coarse then fine: 128 × coarse + fine), `duration`, and `selector`, which has `options`, a list of 1 to 128 values, and whose value is a position in it, from 0. `unipolar`, `bipolar`, `on_off` and `selector` must have a `default`; a route must give a value to parameters without one.
- A `selector` in `[inputs]` or `[params]` accepts optional `names`: a list with one name of one line for each position, for the reader. Any other number of names is an error.
- `[signals]`, optional: written like `[inputs]`, without `optional` nor `names`. A name differs from those of the inputs and outputs. It can be used in `from`, in `to` and, unless it is `midi`, in the `with` and `bank` of nodes. A `selector` signal must have as many positions as what goes to it.
- `[[flows]]`: `from` (an input of the patch or a signal; it can be left out if the first node is `lfo`), optional `through` (node list) and `to` (an output of the patch, a signal, or `"$name"`: a `unipolar`, `bipolar`, `on_off`, `selector` or `duration` parameter that the flow sets instead of sending). Optional `name`: a title of one line for the reader, which nothing refers to and which need not be unique.

In a node, `"$name"` stands for the value of a parameter of the type the key takes. It can replace `channel`, `note`, `first`, `below`, `root`, `cc`, `velocity`, `semitones`, `intervals`, `bank`, `time`, and every key of an `arpeggiator`, an `envelope` or an `lfo` except `type`, and elements of `channels`, of `except_channels`, of `except_cc`, of the `cc` list and of `out`. Every option of a selector must fit.

A duration is a text from 0 to 60 s, with the unit `ms`, `s`, `Hz` (the period) or `bpm` (a beat), such as `"300ms"`; or a note value `<n>/<d>`, a fraction of a whole note, `d` being a power of two up to 64, optionally followed by `t` (× 2/3) or `.` (× 3/2), up to 4 whole notes. A beat is a quarter note.

Every input and output that is not optional must be connected; a route needs no `from` for a patch without input. Flows with an unconnected end are ignored, but a route needs at least one flow. An input, output or parameter that no flow uses gives a warning; setting a parameter is not using it. So does a signal that no flow reads; one that is read but that no flow goes to is an error.

## Value types
Every value in a flow has a type: on/off (switch), unipolar 0..1 (adc), bipolar -1..1, selector 0..n, duration, trigger (no released state), note, other MIDI. In v0, no input or node uses trigger yet. An encoder gives a unipolar, a bipolar or a selector.

A node accepts some types and passes the others unchanged. It is a load error if a node can never receive a type it accepts, if a flow lets nothing through, or if a flow ends with something other than MIDI.

## Nodes
Only `filter` drops by choice.

| Node | Parameters | Behaviour |
|---|---|---|
| `filter` | `type` (note, cc, pitchbend, program, aftertouch, clock or sysex; one or a list), `channels` list, `cc` list (needs cc in `type`), and the same with `except_`: `except_type`, `except_channels`, `except_cc`; at least one, and not a key with its `except_` | keeps the messages that match every key without `except_` and none of the others. `cc` and `except_cc` only concern CCs. `channels` drops the messages without a channel, unless `type` names them. `clock` is clock, start, continue, stop and song position. The other system messages have no type: `type` drops them |
| `set_channel` | `channel` 1..16 | changes channel messages only |
| `range` | `out = [min, max]`, usually within 0..1, or -1..1 for a bipolar value | maps a unipolar or on/off value to a unipolar value, and a bipolar value to a bipolar one, whose centre stays 0; `min` may be larger than `max` |
| `curve` | `in` and `out`, lists of 2 to 16 numbers, optional `as` | maps a unipolar, on/off or bipolar value through points joined by straight lines. `in` goes from 0 (-1 for a bipolar value) to 1, strictly increasing. The type is kept, unless `as` is `unipolar` or `bipolar` |
| `abs` | none | absolute value of a unipolar or bipolar value, as a unipolar |
| `invert` | none | 1 - value for a unipolar, the opposite of a bipolar, the other state of an on/off value, and the position counted from the last one for a selector. The type is kept |
| `sum`, `diff`, `avg`, `mul`, `min`, `max` | `with`: an input of the patch, or a list without duplicates | calculates with the value received and these inputs, which must be unipolar, bipolar or on/off. The result is bipolar if one of them is, otherwise unipolar |
| `to_cc` | `cc`, `channel` | unipolar, on/off or bipolar value (0 becomes 64) to Control Change |
| `to_pitchbend` | `channel` | unipolar, on/off or bipolar value to Pitch Bend, on 14 bits, 0 being the centre for all of them |
| `to_aftertouch` | `channel` | unipolar or on/off value to Channel Pressure |
| `to_program` | `channel`, optional `bank`: a bank, or `{ from = "<input>", options = [<bank>, ...] }` with a selector input of the patch and one bank for each of its positions | selector position to Program Change, position 0 being program 0. A bank is sent just before, as CC 0 then CC 32 |
| `to_note` | `note`, `channel`, `velocity` 0..1 (default: MIDI velocity 100) | on: note on; off: note off |
| `to_duration` | `out = [first, last]`, two durations, neither being 0 nor a note value | unipolar or on/off value to a duration, for a parameter: first × (last / first) ^ value, the value being limited to 0..1 |
| `delay` | `time`, a duration | holds everything back except the messages without a channel. Not in a flow that sets a parameter, nor before a node that reads other inputs |
| `arpeggiator` | `step`, a duration of 5 ms or more; optional `order`: `up` (default), `down`, `up_down`, `up_down_twice`, `played`, `random` or `chord`; optional `octaves` 1..4 (default 1); optional `gate` 0..1 (default 0.5); optional `swing` 0..1 (default 0); optional `hold`, true or false (default); optional `hits` 0..32 with `steps` 1..32 (`hits` ≤ `steps`), and optional `offset` 0..31 (default 0) | plays the notes that are held one after the other, one per step. Once in a flow at most, and not in a flow that sets a parameter |
| `envelope` | optional `attack`, `decay` and `release`, durations (default 0); optional `sustain` 0..1 (default 1); optional `velocity` 0..1 (default 0); optional `retrigger`, true (default) or false; optional `one_shot`, true or false (default) | notes and on/off values to a unipolar value that moves with time. The other messages are dropped. Not before a `delay` |
| `lfo` | `period`, a duration of 20 ms or more; optional `shape`, `sine` (default), `triangle`, `saw`, `square`, `random` or `drift`; optional `type`, `unipolar` (default) or `bipolar`; optional `depth` 0..1 (default 1), `symmetry` 0..1 (default 0.5) and `phase` 0..1 (default 0); optional `retrigger`, true (default) or false | gives a value that moves in cycles, 0..1 or -1..1: all the time as the first node of a flow without `from`; otherwise, from notes and on/off values, the other messages being dropped. Not before a `delay`. A `symmetry` on `saw`, `random` or `drift`, and `retrigger = false` without `from`, give a warning |
| `chord` | `intervals`, e.g. `[0, 4, 7]`, without duplicates | one note on/off per interval; results outside 0..127 are dropped |
| `scale` | `root` 0..127, `intervals` as for `chord`, optional `outside`: `move` (default) or `drop` | keeps notes and polyphonic aftertouch in the scale, in every octave: a note outside it moves to the nearest one, the lower of two, or is dropped |
| `velocity` | `out`, optional `in` (default `[0, 1]`), as for `curve`, but `in` goes from 0 to 1 | maps the velocity of note ons through points; the result is 1 to 127. Note offs are unchanged |
| `transpose` | `semitones` -127..127 | moves notes and polyphonic aftertouch; results outside 0..127 are dropped |
| `split` | `first` and `below`, 0..127, at least one | drops notes and polyphonic aftertouch lower than `first`, or not lower than `below`. `first` not lower than `below` is an error, unless a control sets one of them or `first` is 0 |

As a result, `range`, `curve`, the calculations and the `to_` nodes on a `midi` input are load errors, and so are `to_note` after `range` and `to_aftertouch` on a bipolar value.

## Behaviour
- Channels are written 1..16.
- Between nodes, a value may go beyond its usual range; it is limited when it becomes MIDI. In the `out` of `range`, `curve` and `velocity`, a number beyond 10 gives a warning.
- ADC value = raw / 1023. MIDI value = round(value * 127). A CC, an aftertouch or a pitch bend is sent only when its MIDI value changes and the raw value moved by at least `deadband` since the last one. The deadband is ignored when the new value is the one sent with the pot at either end (0 and 127 without `range`), or the centre of a pitch bend.
- With `pickup`, a control sends a CC only if its MIDI value is equal to the last one sent for this CC, channel and output, or if it has passed it since its previous movement. Whatever sent this last value counts. The control also takes over when it gives its highest value and the one to reach is higher, or its lowest and the one to reach is lower. When no value is known, it sends at once; those of an output are forgotten each time it is connected. The position of a control is unknown until it moves, and after its device is unplugged. `pickup` acts on CCs only, not on parameters nor on flows with a calculation; if no flow uses it, it gives a warning. `--log-events` prints once each value that a control waits for.
- The contacts of a wired encoder are followed step by step, so that bounces cancel out. A click counts when they reach the state that they have at rest.
- An encoder moves by one step per click, 1 / `steps` of the travel, or one position for a selector, and stops at both ends. It starts from: for a CC, the position that gives the last value sent for this CC, channel and output, or the nearest value; for a program, the last one sent on this channel and output; for a parameter, directly or through a flow, its value or the nearest one; for the scene, the active one; otherwise, and when nothing is known, its own last value, which is 0 at first. One click that crosses the centre of a bipolar value stops there. It sends nothing if the result is the value in use. It moves only what belongs to the active scene or to no scene. In a flow with a calculation or with a bank chosen live, it has its own value, 0 at first. A pitch bend or an aftertouch that is reset, by a panic or because the device is unplugged, goes back to 0; the other values stay.
- A flow with a calculation (`sum` to `max`) runs again each time one of its inputs moves, with the last value of the others. An input whose value is not known yet is left out; `diff` gives nothing until the value it receives is known. Nodes before the first calculation apply to the value of `from` only. A CC is sent only when it differs from the last one sent by the flow. A pot counts as moved once its raw value has moved by at least `deadband`, or reaches either end. Each input of such a flow is connected to one control; several is an error.
- A `to_program` whose `bank` has a `from` sends the bank and the program each time either changes, once for each event. Without a known bank, the program is sent alone; without a known program, nothing is sent.
- CC inputs: `unipolar` = value / 127. `bipolar` goes from -1 to 1 with 64 at 0. `on_off` is on from 64, and reports changes only. `selector` divides the 128 values into equal zones, and reports changes only. A MIDI value converted and sent unchanged keeps its value.
- Note inputs: `on_off` reports changes only, whatever the velocity. `unipolar` = velocity / 127.
- An adc used as a selector divides its 1024 values into equal zones. It leaves a position once past the border by `deadband`; 0 and 1023 are exempt. More than 16 positions give a warning.
- At startup each pot sends its position. Switches send nothing, but parameters that follow them, and calculations, take their state. A switch closed at startup does not select its scene.
- A button of a group in `[selectors]` selects its position when it turns on; the last one pressed decides. The group reports changes only. The scene and the parameters that follow it are updated before the flows run for the same event, and each flow runs in its usual order. A switch closed at startup gives its position to the parameters only.
- Debounce: a switch change is sent at once, further changes are ignored for `debounce_ms`, then the current state is sent if it differs.
- A switch is closed = 1, open = 0 for `range` and `to_cc`.
- The `panic` switch triggers panic when it closes, then its flows run as usual.
- Note on with velocity 0 is a note off. A note on made or changed by a node has velocity 1 or more.
- Notes are counted per (output, channel, note) by holder, a holder being one flow, one device and the key it received (channel and note): every note on is forwarded, a repeated one from the same holder counts once, and the note stops only when no holder is left. It then gets as many note offs as it had note ons, 16 at most, because a synthesizer may have started a voice for each. A note off nobody holds is forwarded once.
- A note off, or a switch that opens, releases the notes that the same key or switch started, whatever changed since. If it started none, the note off goes through the nodes. A sustain pedal is likewise released on the channels where it was pressed. The polyphonic aftertouch of a held key, and its note off in the flows where it started nothing, use the settings of `split`, `scale`, `transpose` and `set_channel` that applied when the key was pressed.
- A parameter that follows a control has its default value until the control is known. It is updated before the flows run for the same event, and sends nothing by itself.
- A flow that ends in a parameter gives it its result, limited to the range of its type, and sends nothing. It runs before the flows that read the parameter, for the same event, whatever the order in the file; a parameter that depends on itself is an error. The parameter keeps the value of the route, or its default, until a control of the flow moves, and for good if the input is not connected. When several flows set it, the last control moved wins. In a route, such a parameter cannot also follow a control.
- A flow that ends in a signal of another type than `midi` gives it its result, which is not limited, and sends nothing itself. When this value is new, the flows that read the signal run, as when a control moves. For one event, or one instant, all the flows that set parameters and signals run first, each after those that set what it reads, then each flow that sends runs once for all of them; anything that depends on itself is an error. When several flows go to a signal, the last one that moves wins. A new setting in a flow that goes to a signal counts from its next value. A signal without a value is left out of calculations; one that comes from an `envelope` or an `lfo` has its value at rest from startup. A flow that starts from a signal without any connected flow is ignored. What is held through a signal is released when the device that moved it last is unplugged. A `delay` and an `arpeggiator` cannot be used before such a signal.
- A `midi` signal passes each message that it receives on to the flows that read it, at the same instant, in the order of arrival. It counts what is held like an output: a note that several flows hold in it is released when the last one lets go, as it was played, whatever the settings have become; the flows that read it then release what it started. The messages wait until every flow has run for the event, then go on, so those of a signal come after those that the event sends directly. A message without a channel goes through it once for an event. When a device is unplugged or on a panic, what is held through the signal is released. A `delay` and an `arpeggiator` can be used on both sides; they exist once for the signal, for all the flows that read it.
- What a `delay` holds back resumes at its time, before the next event, with the nodes that follow and their settings of that moment. The release of a key waits as long as its note on did, even if `time` has changed. Notes may overtake each other when `time` gets shorter; everything else keeps its order. When the scene changes, only the notes that wait in the old scene are still sent, and what brings a pedal, a pitch bend or an aftertouch back to 0, even if this scene comes back. Unplugging a device drops what comes from it, and a panic drops everything.
- A note value takes its length from the tempo when an event enters `delay`. With `from` in `[clock]`, a beat is 24 times the average interval between ticks, over the last 24 at most and 6 at least, limited to 20..300 bpm. An interval longer than 250 ms, or than 3 times the average, is left out and starts a new measure. Until the first measure, during a pause and once the device is unplugged, the last tempo stays. With `--log-events`, `run` prints it once 24 intervals are known, then when it has changed by 1 bpm.
- An `arpeggiator` keeps the notes that reach it, and passes the rest. At each step, it plays the next note of the sequence made of the notes held at that moment and of the octaves above, without duplicates nor notes above 127; the next one is found from the last one played. While the clock plays (the last of Start, Continue and Stop is not Stop) and if `step` is a note value, the steps are the multiples of `step` in ticks since Start, song position included, and Start begins the sequence again. Otherwise the first note comes at once, and each step is planned from the time planned for the previous one, or from the present when it is late by more than a step. Every second step, counted like the steps, is late by `swing` × `step` / 2, which does not move the others. A note lasts `gate` × the time up to the next step, 5 ms at least, and ends before the next one begins. With `hits`, only `hits` steps in each cycle of `steps` play, spread as evenly as possible, the first one included, then moved later by `offset` modulo `steps`; the cycle is counted like the steps, the others are silent and the sequence does not advance; while playing, more hits than steps is all of them. With `hold`, a note stays when its key goes up; a key pressed when no other is down replaces all the notes that stayed and begins the sequence again, without moving the steps; when `hold` turns off, only the notes whose key is down stay. At the same time, a note ends first, then what a `delay` lets go resumes, then the step is played. Settings are read at each step. When the last key is released or the scene changes, the note that sounds keeps its length and the arpeggio stops; it stops at once when the device of its last keys is unplugged, and on a panic. The devices of a list share one arpeggio for each output. `random` depends only on the events.
- An `envelope` rises to its peak in `attack`, goes down to `sustain` × peak in `decay`, stays there while a key is down, then goes to 0 in `release`, in straight lines from the level of the moment. The peak is 1 - `velocity` × (1 - velocity of the note), or 1 for a button. A key starts the attack if no other is down, or always with `retrigger`. The release begins when the last key goes up, or right after the decay with `one_shot`, which ignores the end of the keys. The length of a phase is read when it begins; levels follow their settings at once. A value is given every 5 ms while it moves and at the end of each phase, after the notes of the same instant; those missed are left out. The nodes after it work as those of a calculation: another input that moves gives a result too, with 0 for an envelope at rest. When the scene changes (before the settings of the new one), when the device of its last keys is unplugged and on a panic, it goes to 0 at once. The devices of a list share one envelope for each output. An envelope that sets a parameter follows the same rules, with these differences: at each instant, it moves before the flows that send run and before what `delay` and `arpeggiator` nodes give; and each key gives a value, even the same one, so that it takes the parameter back from another control.
- An `lfo` without `from` runs while its scene is active, or from startup outside scenes. Its place in the cycle is counted in cycles: while the clock plays and if `period` is a note value, from Start, song position included; otherwise from the moment when it began, adding the time that goes by divided by the `period` of the moment, 20 ms at least, so a new period never makes it jump. `phase` is added to this place. Over a cycle, `triangle` goes from 0 to 1 in `symmetry` × `period`, then back to 0 in the rest of it, in straight lines; `sine` does the same with half a cosine for each side; `saw` goes from 0 to 1; `square` is 1 during `symmetry` × `period`, then 0; `random` has another value for each cycle; `drift` goes from this value to the next one, like `sine`. When `type` is `bipolar`, this becomes -1..1, and `sine`, `triangle` and `saw` begin at their centre, going up. The result is multiplied by `depth`. The random values only depend on the number of the cycle and on the place of the flow in the files. A value is given every 5 ms and at each end of a line; those missed are left out. The nodes after it, and the parameters that it sets, work as for an `envelope`. When its scene ends (before the settings of the new one), on a panic and when the engine stops, it goes to 0 at once; after a panic, it then begins again.
- An `lfo` with a `from` follows the same rules, with these differences. A key begins a cycle if no other is down, or always with `retrigger`; its place is counted from this moment, whatever the clock does. When the last key goes up, it goes on until its place, `phase` included, is a whole number of cycles, then goes to 0 and stops; a key that goes up exactly there stops it at once, unless it went down at the same instant. Each key has other values for `random` and `drift`. When the device of its last keys is unplugged, and after a panic, it stays at 0 until the next key. The devices of a list share one for each output. Each key that begins a cycle gives a value, even the same one, to the parameter that it sets.
- The clock of the engine ticks from startup, 24 times per beat, on the outputs in `to`. Each tick is planned from the time planned for the previous one; when it is late by more than a beat, it goes on from the present. A new tempo counts from the next tick. A tick goes out before what a `delay` lets go at the same time.
- With `from`, the clock, Start, Continue, Stop and song position of this input go to the outputs in `to`, before the flows run. Whatever `from` is, these outputs receive none of these messages from the flows.
- Start is sent when `play` turns on, and the beat is the next tick. When the engine stops, or the device of `from` is unplugged, Stop is sent if the last of Start, Continue and Stop was not Stop. A panic does not send it.
- 1024 events can wait. The release of a note is counted from its note on. When there is no room, new notes are ignored, which gives one message until there is room again, and a value replaces the last one that waits for the same control. An encoder goes on from its own value while something of its flow waits.
- `[[send]]`, then the `send` of the active scene, are sent to an output each time it is connected, startup included. The `send` of a scene is also sent each time a control selects it, even if it is already active, before the flows run for the same event. In each block: the bank as CC 0 then CC 32, the program, then the other CCs by number. Nothing is sent when a scene ends.
- The scene changes before the flows run for the same event, and sends only its `send`. A key, switch or sustain pedal held during the change is released through the old scene, and this release is not sent through the new one. Other messages go to the active scene only.
- The flows of inactive scenes keep up with their controls without sending: their parameters are up to date, and once active they do not send the position of a pot, on/off CC or selector until it changes.
- `run` prints the name of the scene at startup and at each change. With `resume`, it saves the name in `state.toml`, in the same folder, away from the real-time path and at most every 500 ms. The file is replaced as a whole, so a power cut leaves the old or the new one. A file that cannot be read or written gives a message and does not prevent running. With `--for`, `state.toml` is not used.
- SysEx, system common and real-time messages pass through flows without `filter`. When several flows bring the same one to an output, it is sent once: a doubled clock would run twice as fast. Incoming Active Sensing is never forwarded.
- Panic: note off for all tracked notes, 0 for every pitch bend and channel aftertouch that is not at 0, then CC 64 = 0 and CC 123 = 0 on every channel used since startup, for each output. It also runs when the engine stops. It does not send CC 120 (All Sound Off), which would cut the end of the sounds. After a crash, the new engine does not know which channels the previous one used.
- A device missing at startup is not an error: warn, and connect it when it appears. An ambiguous match at startup is an error; on reconnection it is logged and that device stays disconnected.
- The last control that moved the pitch bend or the channel aftertouch of a channel holds it until it is back to 0. When this control returns to 0, 0 is also sent wherever it still holds one: in the previous scene, or on the channel used before a parameter changed. Other CCs keep their last value.
- Device unplugged: release the notes it started, send 0 for the pitch bends and channel aftertouch it holds, and send CC 64 = 0 where it held the sustain pedal and no other input does. Reconnect automatically.
- Invalid configuration: refuse to start with a clear message and exit status 78. Any other failure gives 1.
- The package installs the systemd service `midiweaver@<user>`, off by default. It runs `~/midiweaver` as this user from the start of the Pi, and again 2 seconds after a failure, except status 78.

## Testing
`core` is tested with scenario files and a simulated clock (`tests/scenarios/`). Event keys: `note_on = [channel, note, velocity]`, `note_off = [channel, note, velocity]`, `poly_pressure = [channel, note, value]`, `cc = [channel, number, value]`, `program = [channel, number]`, `channel_pressure = [channel, value]`, `pitch_bend = [channel, -8192..8191]`, `sysex = [bytes]`, `realtime = "clock"|"start"|"continue"|"stop"`, `adc = raw`, `switch = 0|1`, `turn = clicks` (an encoder wired to the Pi, positive to the right). Three events are not messages: `panic = true`, `stop = true` (the engine stops), and `unplug = true` with `from`. The output list must match exactly, in order.

Add property tests: no stuck note after all sources are released; all output values in range.

## Done when
The examples run on a real Pi with no stuck note, and latency has been measured.

## To confirm on hardware
The defaults of `deadband` (4) and `debounce_ms` (10), and the 16 positions above which a potentiometer used as a selector gives a warning. [pi-test.md](pi-test.md) says how to check the first two.
