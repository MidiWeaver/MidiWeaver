# Combine several controls

Several knobs, pedals or switches can make a single value: a pedal that takes a part of a volume, a second knob for fine adjustments, a ceiling. The example `07-combine` does the first one.

## 1. Choose the calculation

| Node | Result | For example |
|---|---|---|
| [`sum`](../nodes/sum.md) | a + b | a knob for fine adjustments |
| [`diff`](../nodes/diff.md) | a - b | a pedal that lowers an effect |
| [`avg`](../nodes/avg.md) | the average | two controls that count equally |
| [`mul`](../nodes/mul.md) | a × b | a pedal that takes a part of a volume |
| [`min`](../nodes/min.md) | the smallest | a ceiling |
| [`max`](../nodes/max.md) | the largest | the control that is pushed further decides |

## 2. Write the patch
A flow starts from one input. The node names the others in `with`:

```toml
[inputs]
fader = "unipolar"
pedal = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "fader"
through = [
  { node = "mul", with = "pedal" },
  { node = "to_cc", cc = 7, channel = 1 },
]
to = "out"
```

`with` also accepts a list, such as `with = ["pedal", "wheel"]`, and numbers, which stay the same: `with = 0.8`, or `with = ["pedal", 0.8]`.

Calculations can follow one another. Here, `trim` is reduced to a tenth, added to the fader, then the pedal takes a part of the whole:

```toml
[inputs]
trim = "unipolar"
fader = "unipolar"
pedal = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "trim"
through = [
  { node = "range", out = [0, 0.1] },
  { node = "sum", with = "fader" },
  { node = "mul", with = "pedal" },
  { node = "to_cc", cc = 7, channel = 1 },
]
to = "out"
```

**The nodes placed before a calculation only change the value that comes from `from`.** An input named in `with` arrives as it is: put the one to transform in `from`, or use a [signal](#add-movements-with-signals) if there are several.

### Set a parameter with the result
A calculation does not have to be sent. With `to = "$name"`, it sets a [parameter](live-control.md#adjust-what-the-knob-does). Here, a pedal takes a part of the loudest velocity chosen with a knob:

```toml
[inputs]
keys = "midi"
knob = "unipolar"
pedal = "unipolar"

[outputs]
out = "midi"

[params]
force = { type = "unipolar", default = 1 }

[[flows]]
from = "knob"
through = [{ node = "mul", with = "pedal" }]
to = "$force"

[[flows]]
from = "keys"
through = [{ node = "velocity", out = [0, "$force"] }]
to = "out"
```

### Add movements with signals
An [envelope](envelopes.md), an [LFO](lfos.md) or a control that goes through nodes is not an input, so `with` cannot name it. Give it a name in `[signals]`: a flow brings its result there, and `with` reads it like an input.

This is the example `26-moving-filter`. The filter follows a knob, opens at each key and moves slowly, all at once:

```toml
[inputs]
keys = "midi"
cutoff = "unipolar"

[outputs]
out = "midi"

[signals]
sweep = "unipolar"
wave = "unipolar"

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "envelope", decay = "300ms", sustain = 0 },
  { node = "range", out = [0, 0.4] },
]
to = "sweep"

[[flows]]
through = [
  { node = "lfo", period = "1s" },
  { node = "range", out = [-0.1, 0.1] },
]
to = "wave"

[[flows]]
from = "cutoff"
through = [
  { node = "sum", with = ["sweep", "wave"] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

```mermaid
flowchart LR
  cutoff[knob] --> sum
  keys --> envelope --> r1[range] --> sweep([sweep]) --> sum
  lfo --> r2[range] --> wave([wave]) --> sum
  sum --> to_cc --> out
```

- With the knob in the middle, the filter goes from 0.4 to 0.6 by itself, and up to 1 with a key.
- **`range` sets how far each movement goes.** The largest ones add up: 1 for the knob, 0.4 for the key and 0.1 for the wave. What goes beyond 1 is sent as 127, so the movement is flat at the top when the knob is high.
- Without signals, three flows would each send CC 74, and the filter would jump from one to the other.
- A controller does not tell the position of its knobs at startup. Until this one is turned, the filter follows the two movements alone, and stays almost closed.

A signal can also be shared: several flows can start from it, for example to send the same movement to the filter and to the volume. Signals carry notes too: see [The same arpeggio on two synthesizers](arpeggios.md#the-same-arpeggio-on-two-synthesizers).

### Signal or parameter?
Both carry a value from a flow to another. **A parameter sets a node, a signal travels between flows.**

| | [Parameter](live-control.md) | Signal |
|---|---|---|
| Written | `"$name"`, in place of a setting | `name`, in `from`, `to` and `with` |
| When it changes | nothing is sent: the next event takes it | the flows that read it run at once |
| From a route | a value or a control | not visible |
| Without any flow | has its own value | is an error if a flow reads it |
| Limited to 0..1 | yes | no, only when it becomes MIDI |

A knob that chooses the depth of a movement, or the kind of a chord, is a parameter. A movement to add to another one is a signal.

## 3. Connect the controls
In `setup.toml`, each input receives its own control:

```toml
[[routes]]
use = "volume"
inputs = { fader = "fader", pedal = "pedal" }
to = "synth"
```

An input used in a calculation can only be connected to one control, not to a list.

## What to expect
- **Moving any of the controls sends the new result.** This is the difference with a [parameter](live-control.md), which sends nothing by itself, even when a calculation sets it.
- A CC is sent only when its value changes. With `mul` and a fader at 0, moving the pedal sends nothing.
- **A control whose position is not known yet is left out.** A MIDI controller does not tell its position at startup: until the pedal moves, the fader acts alone. `diff` waits for the value of `from`.
- Potentiometers and switches wired to the Pi are known from the start. Potentiometers are read one after the other, so a first result may be sent before all of them are counted.
- An `optional` input that is not connected is left out in the same way.
- The result is `bipolar` if one of the values is, otherwise `unipolar`. It may go beyond the usual values, and is limited when it becomes MIDI.
