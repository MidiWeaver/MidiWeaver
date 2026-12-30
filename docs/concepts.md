# Concepts

MidiWeaver takes what your devices send, transforms it, and sends the result to your synthesizers. Five words describe how:

- A **node** is a single operation, such as keeping only the notes or playing a chord.
- A **flow** takes events from one input, passes them through nodes, and sends them to one output.
- A **patch** is a reusable transformation. It contains flows, and names no device.
- A **route** connects your devices through a patch.
- A **scene** is a set of routes that are active together. Scenes are optional.

[Vocabulary](vocabulary.md) lists the other words.

## Three files

| File | Answers | Can be shared |
|---|---|---|
| [`hardware.toml`](reference/hardware-toml.md) | What is connected to this Pi? | no |
| [`patches/<name>.toml`](reference/patch-toml.md) | How is MIDI transformed? | **yes** |
| [`setup.toml`](reference/setup-toml.md) | What goes through which patch, and where? | no |

A patch says what it needs and what it does. You then plug it into your own devices, as you would plug in an effect pedal. The same patch can serve two keyboards, and a patch made by someone else works without editing it.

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

[outputs.synth]
type = "midi"
device = "Synth"
```

`patches/chord-bass.toml`:

```toml
[inputs]
keys = "midi"
knob = { type = "unipolar", optional = true }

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

The knob `chord_knob` sends nothing by itself: it changes the chord played by the next key. [Change a setting while playing](guides/live-control.md) explains it.

A flow can also end in a parameter, with `to = "$name"`: it sends nothing, and its result becomes the setting of other flows. See [Adjust what the knob does](guides/live-control.md#adjust-what-the-knob-does).

Or it can end in a **signal**, a named place inside the patch from which other flows start. A knob, an envelope and an LFO can then move the same filter: see [Add movements](guides/combine-controls.md#add-movements-with-signals). A signal can also carry notes, to [play one arpeggio on two synthesizers](guides/arpeggios.md#the-same-arpeggio-on-two-synthesizers).

Nodes in `through` run in the order they are written. Flows run side by side: each one receives its own copy of the events. A message without a channel, such as the clock or SysEx, is still sent only once to each output. A flow starts from one input, but a node can calculate with others: see [Combine several controls](guides/combine-controls.md).

## Values are normalised
**Inside the engine and in patches, a quantity goes from 0.0 to 1.0, or from -1.0 to 1.0. The MIDI scale only exists at the input and at the output.**

Quantities are converted, identifiers are not:

| | Question | Examples | In a patch |
|---|---|---|---|
| Quantity | how much? | velocity, CC value, pressure, pitch bend | 0.0..1.0 or -1.0..1.0 |
| Identifier | which one? | channel, note, CC number, program | whole number |

Any quantity can therefore drive any other, whether it comes from a potentiometer read on 10 bits, a CC on 7 bits or a pitch wheel on 14 bits.

- A MIDI value that no node changes comes out exactly as it went in.
- `to_note` takes its `velocity` between 0 and 1. Its default stays equivalent to MIDI velocity 100. A note on never goes out with velocity 0, which would mean note off.
- The [`range`](nodes/range.md) node narrows a movement, for example `out = [0.2, 0.8]`, or stretches it.
- Between two nodes, a value may go beyond 1 or below 0. It is limited only when it becomes MIDI, so nothing is lost on the way: a value doubled then halved is unchanged.
- [MIDI messages](reference/midi-messages.md) gives the range and the type of every message and CC.

## Types
Every value has a type, which says what it means. A connection is accepted only if the types match, so a mistake is found before playing.

| Type | Meaning | Comes from |
|---|---|---|
| `midi` | the messages of a MIDI device | a keyboard, a controller |
| `unipolar` | 0.0..1.0 | a knob, a fader, a potentiometer |
| `bipolar` | -1.0..1.0, with a neutral position | a pan knob |
| `on_off` | two states | a switch, a button, a pedal |
| `selector` | one position out of several, counted from 0 | a knob declared as a selector |
| `duration` | a length of time, such as 300 ms or 4 Hz | a knob, through [`to_duration`](nodes/to_duration.md) |

`unipolar` and `bipolar` are the two **numeric** types: they say how much. A `unipolar` starts from nothing, like a volume; a `bipolar` goes both ways from a neutral position, like a pan or a pitch wheel.

A **`duration`** has no natural maximum, so it is not a number from 0 to 1. It never leaves a patch: it only sets [parameters](reference/patch-toml.md#durations), such as the time of a [`delay`](nodes/delay.md). It can also be a note value, such as an eighth note, which follows the [tempo](guides/tempo.md).

There is one automatic conversion: an `on_off` connected to a `unipolar` gives 0 or 1. A `unipolar` never becomes a `selector` by itself: declare the knob with `as = "selector"`. In a patch, the [`curve`](nodes/curve.md) node turns a `unipolar` into a `bipolar`, or the reverse.

## The contract of a patch
The `[inputs]`, `[outputs]` and `[params]` of a patch are all you need to know to use it, without reading its flows. A patch can therefore be checked on its own, and changed inside without breaking the setups that use it. Its signals are not part of the contract: nothing outside sees them.

## Several devices
An input or an output accepts a list:

```toml
[[routes]]
from = ["keyboard", "pads"]
use = "chord"
to = ["synth", "module"]
```

This is not the same as writing two routes. Each route has its own copy of the patch, whereas the devices of a list share one. Most nodes give the same result either way, but not an [`arpeggiator`](nodes/arpeggiator.md), which remembers the keys that are held:

| | C held on one keyboard, E on the other |
|---|---|
| Two routes | two arpeggios, one per keyboard |
| One route with a list | a single C-E arpeggio |

To treat two devices *differently*, write a patch with two inputs.

- Every device of a list must match the type of the input. The same name twice is an error.
- A note held on two keyboards stops when the last one releases it. The synthesizer then gets one note off per note on, 16 at most, in case it started a voice for each.
- When two knobs feed one input, the last one moved wins.
- In a route, a parameter follows a single control, never a list.

## Order
Routes run one after the other, never at the same time, and everything caused by one event is sent before the next is handled. [setup.toml](reference/setup-toml.md#order) gives the exact order.

[From a key to a sound](pipeline.md) follows an event through the engine, step by step.
