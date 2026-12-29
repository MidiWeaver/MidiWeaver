# Setups, routes and patches

**Status: implemented, except where stated.** This page explains the whole model and the reasons behind it. [spec-v0.md](spec-v0.md) says exactly what the engine accepts today: patches with fixed parameters, system patches, lists of devices, CCs as inputs, parameters that follow a control and scenes. `bipolar` and `on_off` parameters are **not available yet**: no node has a setting of these types.

The [examples](../examples) only use what works today.

## Why separate files
The first version of MidiWeaver had a single `patch.toml`, which mixed two things: how MIDI is transformed, and which of *your* devices it applies to. This had three drawbacks:

- a patch could only be checked together with the `hardware.toml` it was written for;
- using the same chord on two keyboards meant copying the routes;
- channels and CC numbers were written in the patch, so someone else had to edit it to use it.

The current format separates the two. A patch says what it needs and what it does, without naming any device. You then plug it into your own devices, as you would plug in an effect pedal.

## Three files

| File | Answers | Can be shared |
|---|---|---|
| `hardware.toml` | What is connected to this Pi? | no |
| `patches/<name>.toml` | How is MIDI transformed? | **yes** |
| `setup.toml` | What goes through which patch, and where? | no |

And five words:

- A **scene** is a set of routes that are active together.
- A **route** connects inputs to outputs through a patch.
- A **patch** is a reusable transformation. It contains flows.
- A **flow** takes events from one input of the patch, passes them through nodes, and sends them to one output.
- A **node** is a single operation, such as `filter` or `chord`.

## A complete example
A keyboard plays chords on one channel and a bass line on another. One knob selects the kind of chord, another sets the brightness.

`hardware.toml`:

```toml
[inputs.keyboard]
type = "midi"
device = "MPK mini"

[inputs.controller]
type = "midi"
device = "nanoKONTROL"

[inputs.chord_knob]
type = "cc"
source = "controller"
channel = 1
cc = 16
as = "selector"

[inputs.cutoff]
type = "cc"
source = "controller"
channel = 1
cc = 74
as = "numeric"

[outputs.synth]
type = "midi"
device = "Synth"
```

`patches/chord-bass.toml`:

```toml
[inputs]
keys = "midi"
knob = { type = "numeric", optional = true }

[outputs]
out = "midi"

[params]
chord = { type = "selector", options = [[0, 4, 7], [0, 3, 7], [0, 4, 7, 10]], default = 0 }
chord_channel = { type = "channel", default = 1 }
bass_channel = { type = "channel", default = 2 }

# Chords
[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "chord", intervals = "$chord" },
  { node = "set_channel", channel = "$chord_channel" },
]
to = "out"

# Bass, one octave down
[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "chord", intervals = [-12] },
  { node = "set_channel", channel = "$bass_channel" },
]
to = "out"

# Brightness
[[flows]]
from = "knob"
through = [
  { node = "range", out = [0.2, 0.8] },
  { node = "to_cc", cc = 74, channel = "$chord_channel" },
]
to = "out"
```

`setup.toml`:

```toml
[[routes]]
use = "chord-bass"
inputs = { keys = "keyboard", knob = "cutoff" }
outputs = { out = "synth" }
params = { chord = "chord_knob", bass_channel = 3 }
```

Nodes in `through` run in the order they are written. Flows run side by side: each one receives its own copy of the events.

## Values are normalised
**Inside the engine and in patches, a quantity is always between 0.0 and 1.0, or between -1.0 and 1.0. The MIDI scale only exists at the input and at the output.**

Quantities are converted, identifiers are not:

| | Question | Examples | In a patch |
|---|---|---|---|
| Quantity | how much? | velocity, CC value, pressure, pitch bend | 0.0..1.0 or -1.0..1.0 |
| Identifier | which one? | channel, note, CC number, program | whole number |

Any quantity can therefore drive any other, whether it comes from a potentiometer read on 10 bits, a CC on 7 bits or a pitch wheel on 14 bits.

- A MIDI value that no node changes comes out exactly as it went in.
- `to_note` takes its `velocity` between 0 and 1. Its default stays equivalent to MIDI velocity 100. A note on never goes out with velocity 0, which would mean note off.
- The `range` node remains: it narrows a movement within 0..1, for example `out = [0.2, 0.8]`.

## The contract of a patch
`[inputs]`, `[outputs]` and `[params]` form the contract: everything a user must know to use the patch, without reading its flows. It also lets a patch be checked on its own.

### Types

| Type | Meaning | Input | Parameter | Can follow a control |
|---|---|---|---|---|
| `midi` | the messages of a MIDI device | yes | no | – |
| `numeric` | 0.0..1.0 | yes | yes | yes |
| `bipolar` | -1.0..1.0, with a neutral position | yes | yes | yes |
| `on_off` | two states | yes | yes | yes |
| `selector` | one position out of several, counted from 0 | yes | yes | yes |
| `channel` | 1..16 | no | yes | no |
| `note`, `cc` | 0..127 | no | yes | no |
| `intervals` | a list such as `[0, 4, 7]` | no | yes | through a `selector` |

All outputs are `midi` for now.

A selector says how many positions it has: `positions = 8` for an input, or a list of `options` for a parameter. The travel of the control is divided into that many equal zones.

There is **one automatic conversion**: an `on_off` source connected to a `numeric` input gives 0 or 1. In particular, a `numeric` source never becomes a selector by itself: it must be declared as one ([below](#choosing-a-position)). Any other mismatch is an error when the configuration is loaded, and the message says where:

```text
setup.toml:3: input `knob` of patch `chord-bass` expects numeric, but `controller` is midi
```

### Optional inputs and outputs
Every input and output must be connected, unless the patch marks it `optional = true`. The flows that use an unconnected one are ignored. In the example, someone without a controller can leave `knob` out and still play chords. It is an error if no flow is left. An input, output or parameter that no flow of the patch uses only gives a warning.

### Parameters
A flow uses a parameter by writing `"$name"` in place of a value.

- `numeric`, `bipolar`, `on_off` and `selector` parameters must have a `default`, because they can follow a control whose position is not known yet. Leaving it out is an error in the patch.
- The other types may have none; the route must then give the value.

## Using a CC as a control
A knob on a MIDI controller can do the same job as a potentiometer wired to the Pi. Give it a name in `hardware.toml`, since "this knob sends CC 74" is a fact about the hardware. If you change controllers, only that file changes.

`as` says how to read the CC:

| `as` | Conversion | Typical use |
|---|---|---|
| `numeric` | 0..127 to 0.0..1.0 | knob, fader, breath |
| `bipolar` | 0..127 to -1.0..1.0, 64 being 0 | pan |
| `on_off` | on from 64 | pedal, button |
| `selector` | equal zones, as many as the patch asks for | choosing a sound or a chord |

`as` is optional: each CC has a default type, which suits its MIDI meaning. The sustain pedal (CC 64) is `on_off`, pan (CC 10) is `bipolar`, and most others are `numeric`. [midi-messages.md](midi-messages.md#control-changes) lists them all. Write `as` when your controller uses the number for something else, such as a fader that sends CC 64. `relative`, for encoders, will come later: brands encode it in different ways.

A named control can be used in two ways. To tell them apart, ask: **if I turn the knob without playing anything, is a message sent?**

**As an input: yes.** The knob is the source of the message. Here it sets the reverb of the synthesizer:

```toml
[[routes]]
from = "cutoff"
use = "to_cc"
params = { cc = 91, channel = 1 }
to = "synth"
```

**As the value of a parameter: no.** The knob changes how something else is processed. In the complete example, turning `chord_knob` sends nothing: the next key pressed plays the new chord.

A parameter is either fixed:

```toml
params = { chord = 1 }
```

or follows the control:

```toml
params = { chord = "chord_knob" }
```

The same control can do both at once, in as many routes as you like.

Rules for a parameter that follows a control:

- Until the position of the control is known, the default value applies. MidiWeaver reads a potentiometer at startup, but a MIDI controller only reports a knob once it is moved.
- A change applies to the events that follow. It sends nothing by itself.
- **A note off uses the settings its note on had.** If you change chords while holding a key, the notes released are the ones that were played, so none is left stuck. The sustain pedal follows the same rule.

### Choosing a position
A potentiometer wired to the Pi is `numeric` by default. It can be declared as a selector too:

```toml
[inputs.chord_knob]
type = "adc"
chip = "mcp3008"
bus = "spi0.0"
channel = 1
as = "selector"
```

How many positions make sense depends on the source. A CC has 128 exact values. A potentiometer is measured with some noise: with 128 positions, each would be only 8 measurement steps wide, too narrow to stay in, let alone to aim at by hand.

- MidiWeaver **warns** when a patch has more positions than its source gives cleanly: 16 for a potentiometer, 128 for a CC. The configuration still runs. The figure of 16 is an estimate, to be checked on hardware.
- A potentiometer changes position only once it is past the border between two zones by at least `deadband`, so that it does not hesitate when left on a border.

An encoder will suit long lists better, with one position per click.

### The CC still reaches its device's routes
Naming a CC does not remove it from its device. If the whole controller is also routed to the synthesizer, CC 74 still goes through that route. To leave it out, write `{ node = "filter", except_cc = [74] }`: it lets everything else through.

## Routes
A route gives a patch its inputs, outputs and parameters. Two shortcuts keep simple cases short:

- `from` replaces `inputs` when the patch has a single input, and `to` replaces `outputs` when it has a single output;
- without `use`, the patch is `thru`.

A pass-through is therefore a route like any other:

```toml
[[routes]]
from = "keyboard"
to = "synth"
```

### System patches
These patches are built into MidiWeaver. They cannot be modified and their names are reserved, so that a shared patch behaves the same everywhere.

| Patch | Does | Parameters |
|---|---|---|
| `thru` | passes everything unchanged | none |
| `set_channel` | changes the channel | `channel` |
| `to_cc` | turns a control into a CC | `cc`, `channel` |
| `to_note` | turns a switch into a note | `note`, `channel`, `velocity` |

### Several devices
An input or an output accepts a list:

```toml
[[routes]]
from = ["keyboard", "pads"]
use = "chord"
to = ["synth", "module"]
```

This is not the same as writing two routes. Each route has its own copy of the patch, whereas the devices of a list share one. Nodes without memory give the same result either way, but an arpeggiator would not:

| | C held on one keyboard, E on the other |
|---|---|
| Two routes | two arpeggios, one per keyboard |
| One route with a list | a single C-E arpeggio |

To treat two devices *differently*, write a patch with two inputs.

- Every device of a list must match the type of the input. The same name twice is an error.
- A note held on two keyboards stops when the last one releases it. The synthesizer then gets one note off per note on, 16 at most, in case it started a voice for each.
- When two knobs feed one input, the last one moved wins.
- A parameter follows a single control, never a list.

### Order
Routes run one after the other, never at the same time: first those written outside scenes, then those of the active scene, each group in file order. Within a route, flows also run in file order. All messages caused by one event are sent in that order before the next event is handled.

Every route receives its own copy of the event, so the order does not change *what* is sent. It matters when one message prepares another, such as a reverb setting followed by a note.

## Scenes
Scenes are optional. Routes written outside a scene are always active; those of a scene are active only while it is selected. `start` names the first scene, and is only needed when there are scenes.

```toml
start = "verse"

[[routes]]                    # always active
from = "keyboard"
to = "piano"

[[scenes.verse.routes]]       # only in "verse"
from = "pads"
use = "chord"
to = "synth"

[[scenes.chorus.routes]]      # only in "chorus"
from = "pads"
to = "synth"
```

### Changing scenes
`scene`, in the `[controls]` section of `setup.toml`, says what changes the scene. There are two ways to write it. A button for each scene goes straight to the one you want:

```toml
[controls]
scene = { verse = "button_1", chorus = "button_2" }
```

A selector has one position per scene, and crosses those in between when turned quickly:

```toml
[controls]
scene = { from = "scene_knob", scenes = ["verse", "chorus", "verse", "bridge"] }
```

- A button must be an `on_off` input: a wired switch, or a CC with `as = "on_off"`. It acts when pressed; releasing it does nothing.
- The knob must be a `selector` input. The same scene may have several positions.
- `start` applies until the control is known. A wired knob is read at startup, so its position decides.
- A scene that no control selects, and that is not the first one, gives a warning.
- `from` and `scenes` cannot be names of scenes, so that the two ways are never confused.

The event that changes the scene is then handled by the new scene, not by the old one.

When the scene changes:

| | What happens |
|---|---|
| Routes outside scenes | continue without interruption |
| Patches of the old scene | stop, and receive nothing new |
| Patches of the new scene | start afresh, even if the old scene used the same patch |
| A key still held | the note continues, and its release follows the old route |
| A sustain pedal still held | same rule, so that the old synthesizer is not left sustaining |
| Positions of controls | kept: a parameter takes the known position at once |
| Knobs used as inputs | send nothing until they are turned |
| Messages | the change itself sends none |

Only notes and the sustain pedal are released. Another CC sent by the old scene, such as an effect turned on by a button still held, keeps its last value in the synthesizer.

To keep a patch running across scenes, put its route outside them.

## Decided for later
- **Changing scenes** from a Program Change or the web UI.
- **Sending settings when a scene starts**, such as a program for the synthesizer.
- **Intermediate points**: naming a point in a patch so that several flows share the nodes before it. Copying those nodes gives the same result today. It will not with nodes that have memory or randomness, and the engine will then need to run them only once. Existing patches will stay valid.
- **Durations and tempo**, which have no natural maximum and so do not fit in 0..1. To be settled with the first node that needs one.
