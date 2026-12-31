# patches/&lt;name&gt;.toml

A reusable transformation, which names no device. The name of the file is the name of the patch: letters, digits, `-` and `_`. The names of the [system patches](system-patches.md) are reserved.

```toml
[inputs]
keys = "midi"
knob = { type = "unipolar", optional = true }

[outputs]
out = "midi"

[params]
channel = { type = "channel", default = 1 }

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "set_channel", channel = "$channel" },
]
to = "out"

[[flows]]
from = "knob"
through = [{ node = "to_cc", cc = 74, channel = "$channel" }]
to = "out"
```

## Inputs and outputs: `[inputs]`, `[outputs]`
`<name> = "<type>"`, or a table:

| Key | Values | Default |
|---|---|---|
| `type` | see below; outputs are always `midi` | required |
| `optional` | `true`, `false` | `false` |
| `positions` | 2..128, for a `selector` | required for a `selector` |
| `names` | for a `selector`: a [name for each position](#names-of-positions) | none |

| Type of input | Receives |
|---|---|
| `midi` | the messages of a MIDI device |
| `unipolar` | 0.0..1.0, or an `on_off` read as 0 or 1 |
| `bipolar` | -1.0..1.0 |
| `on_off` | two states |
| `selector` | one position out of `positions`, counted from 0 |

A patch whose flows all have no `from`, because they begin with [`lfo`](../nodes/lfo.md), needs no `[inputs]`.

The flows of an optional input or output that is not connected are ignored. At least one flow must remain.

## Parameters: `[params]`
`<name> = { type = "<type>", default = <value> }`

| Type | Value | `default` | Can follow a control |
|---|---|---|---|
| `unipolar` | 0.0..1.0 | required | yes |
| `bipolar` | -1.0..1.0 | required | yes |
| `on_off` | `true` or `false` | required | yes: a button is on while it is down, or changes at each press with [`toggle`](hardware-toml.md#toggle) |
| `selector` | a position in `options`, a list of 1 to 128 values, from 0 | required | yes |
| `channel` | 1..16 | optional | no |
| `note` | 0..127 | optional | no |
| `cc` | 0..127 | optional | no |
| `semitones` | -127..127 | optional | no, but a `selector` of semitones can |
| `intervals` | a list of semitones, such as `[0, 4, 7]` | optional | no, but a `selector` of lists can |
| `bank` | 0..16383, or a pair such as `[63, 2]`: see [`to_program`](../nodes/to_program.md#banks) | optional | no, but a `selector` of banks can |
| `duration` | 0 to 60 s, such as `"300ms"`: see [Durations](#durations) | optional | through a [flow](#flows-that-set-a-parameter) with [`to_duration`](../nodes/to_duration.md); a `selector` of durations can directly |

The `options` of a `selector` are written like the setting that they replace: numbers, lists such as `[0, 4, 7]`, durations such as `"1/8"`, or words such as `"up"` for the `order` of an [`arpeggiator`](../nodes/arpeggiator.md) or `"sine"` for the `shape` of an [`lfo`](../nodes/lfo.md). All of them must be valid there.

Without a `default`, the route must give the value.

### Names of positions
The positions of a `selector`, input or parameter, can have names:

```toml
[inputs]
keys = "midi"
sound = { type = "selector", positions = 3, names = ["piano", "organ", "strings"] }

[outputs]
out = "midi"

[params]
chord = { type = "selector", options = [[0, 4, 7], [0, 3, 7], [0, 7]], names = ["major", "minor", "power"], default = 0 }

[[flows]]
from = "keys"
through = [{ node = "chord", intervals = "$chord" }]
to = "out"

[[flows]]
from = "sound"
through = [{ node = "to_program", channel = 1 }]
to = "out"
```

- There is one name for each position, in order. A missing or extra one is an error.
- They are only for the reader, here and in the [web page](../guides/web.md). `default` and the routes still use the number of the position.

### Durations
A duration is a text, without a space: a number and a unit, or a note value.

| Written | Means |
|---|---|
| `"250ms"` | 250 milliseconds |
| `"1.5s"` | 1.5 seconds |
| `"4Hz"` | the time between two beats when there are 4 per second: 250 ms |
| `"120bpm"` | a beat at this tempo: 500 ms |
| `"1/8"` | an eighth note: half a beat |
| `"1/8t"` | an eighth note of a triplet: a third of a beat |
| `"1/8."` | a dotted eighth note: three quarters of a beat |

- With a unit, it goes from 0 to 60 s.
- A note value is a fraction of a whole note, whose second number is 1, 2, 4, 8, 16, 32 or 64. The first one may be larger than 1: `"3/16"` is the same as `"1/8."`. The longest is four whole notes, `"4/1"`.
- A note value needs a tempo, in [`[clock]`](setup-toml.md#tempo-clock). See [Follow a tempo](../guides/tempo.md).

### In the nodes
Write `"$name"` in place of a value. The page of each [node](../nodes/README.md) says which keys accept it.

## Signals: `[signals]`
A signal is a named place inside the patch: flows arrive there, and others leave from it. It is declared like an input, `<name> = "<type>"` or a table, but the routes do not see it. It has no `optional` and no `names`.

```toml
[inputs]
keys = "midi"
cutoff = "unipolar"

[outputs]
out = "midi"

[signals]
sweep = "unipolar"

[[flows]]
from = "keys"
through = [{ node = "envelope", decay = "300ms", sustain = 0 }]
to = "sweep"

[[flows]]
from = "cutoff"
through = [
  { node = "sum", with = "sweep" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

| Type | The flow must end with |
|---|---|
| `midi` | MIDI messages |
| `unipolar` | a `unipolar` or an `on_off` |
| `bipolar` | a `bipolar` |
| `on_off` | an `on_off` |
| `selector`, with `positions` | a `selector` with as many positions |

A signal carries [values](#signals-that-carry-a-value) or [MIDI messages](#signals-that-carry-midi). In both cases:

- **Its name is used like that of an input**, in `from` and in the `with` of a calculation. It must differ from those of the inputs and outputs.
- **When something arrives, the flows that read it run.** This is the difference with a parameter, which only [sets a node](../guides/combine-controls.md#signal-or-parameter).
- The order in the file does not matter. A signal that depends on itself is an error.
- Each route has its own signals. If it gives a list of devices to an input or an output, they share them.
- A flow whose input is not connected is ignored, and so are the flows that start from its signal.
- Reading a signal that no flow goes to is an error. A signal that no flow reads gives a warning.

### Signals that carry a value
- **They all move first, then the flows that send.** If an envelope and an LFO move at the same instant, a sum of both gives a single CC.
- If several flows go to the same signal, the last one that moves wins. To add them, use one signal for each and [`sum`](../nodes/sum.md).
- Its value may go beyond the usual ones, as between two nodes: it is limited only when it becomes MIDI.
- Before a flow gives it a value, it is left out of calculations, like a knob whose position is not known. What comes from an `envelope` or an `lfo` is known from the start: it is the value at rest.
- [`delay`](../nodes/delay.md) and [`arpeggiator`](../nodes/arpeggiator.md) cannot be used in a flow that goes to such a signal.

### Signals that carry MIDI
The nodes before the signal work once, and all the flows that start from it receive the same messages. Here, two synthesizers play the same random notes:

```toml
[inputs]
keys = "midi"

[outputs]
high = "midi"
low = "midi"

[signals]
arpeggio = "midi"

[[flows]]
from = "keys"
through = [{ node = "arpeggiator", step = "1/8", order = "random" }]
to = "arpeggio"

[[flows]]
from = "arpeggio"
to = "high"

[[flows]]
from = "arpeggio"
through = [{ node = "transpose", semitones = -12 }]
to = "low"
```

- If several flows go to the same signal, their messages are **merged**, as on an output: a note held by two of them stops with the last one.
- **A note stops wherever it was sent**, even if a setting has changed since, before or after the signal.
- All nodes can be used on both sides, `delay` and `arpeggiator` included. To send a value to it, end the flow with a node such as `to_cc`.
- It has no value: `with` cannot read it.
- The clock and the other messages without a channel go once to each output, whatever the way they take.

## Flows: `[[flows]]`

| Key | Value | Default |
|---|---|---|
| `from` | an input of the patch or a [signal](#signals-signals); nodes such as [`mul`](../nodes/mul.md) and [`to_program`](../nodes/to_program.md#banks) can use others | required, except when the first node is [`lfo`](../nodes/lfo.md), which then runs by itself |
| `through` | a list of [nodes](../nodes/README.md), run in order | none: everything passes |
| `to` | an output of the patch, a [signal](#signals-signals), or `"$name"` to set a [parameter](#flows-that-set-a-parameter) | required |
| `name` | a title of one line, such as `"Bass, one octave lower"` | none |

`name` is only for the reader: the [web page](../guides/web.md) shows it above the flow. Nothing refers to it, and several flows can have the same one.

Each flow receives its own copy of the events. To an output, it must end with MIDI. Every node must be able to receive something it handles; otherwise, loading the patch is an error.

An input, an output or a parameter that no flow uses gives a warning. Setting a parameter does not count as using it.

### Flows that set a parameter
With `to = "$name"`, the flow sends nothing: it gives its result to a parameter. A control can then go through nodes before it changes a setting:

```toml
[inputs]
keys = "midi"
knob = { type = "unipolar", optional = true }

[outputs]
out = "midi"

[params]
force = { type = "unipolar", default = 0.8 }

[[flows]]
from = "knob"
through = [{ node = "range", out = [0.3, 1] }]
to = "$force"

[[flows]]
from = "keys"
through = [{ node = "velocity", out = [0, "$force"] }]
to = "out"
```

| Type of the parameter | The flow must end with |
|---|---|
| `unipolar` | a `unipolar` or an `on_off` |
| `bipolar` | a `bipolar` |
| `on_off` | an `on_off` |
| `duration` | a `duration`, from [`to_duration`](../nodes/to_duration.md) |
| `selector` | a `selector` with as many positions as the parameter has `options` |

The other types cannot be set by a flow.

- Until a control of the flow moves, the parameter keeps its value: the one of the route, or its `default`. It also does if the input is not connected.
- The value is limited to the range of the type: 0 to 1, or -1 to 1.
- The order in the file does not matter: a parameter is always set before the flows that read it run. A parameter that depends on itself is an error.
- If several flows set the same parameter, the last control moved wins.
- With an [`envelope`](../nodes/envelope.md#move-a-setting), the keys move the parameter. It counts as a control that moves at each key, then as long as its value changes. With an [`lfo`](../nodes/lfo.md#move-a-setting), the parameter moves all the time, or while a key is down.
- [`delay`](../nodes/delay.md) and [`arpeggiator`](../nodes/arpeggiator.md) cannot be used in such a flow.
- In a route, a parameter that a connected flow sets cannot also follow a control.
