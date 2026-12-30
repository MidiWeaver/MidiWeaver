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

`with` also accepts a list, such as `with = ["pedal", "wheel"]`.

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

**The nodes placed before a calculation only change the value that comes from `from`.** An input named in `with` arrives as it is: put the one to transform in `from`.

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
