# Change a setting while playing

A knob, a fader or a switch can change how a patch behaves, while you play. The example `05-live` does this: a knob selects the kind of chord.

## 1. Name the control
The [web page](web.md#devices-add-a-knob-a-pedal-a-synthesizer) does this step when you move the knob. By hand, write it in `hardware.toml`. It can be a control of a MIDI controller:

```toml
[inputs.chord_knob]
type = "cc"
source = "controller"     # the name of a MIDI input
channel = 1
cc = 16
as = "selector"
```

or another message of a MIDI device, such as the [pitch wheel or the aftertouch](../reference/hardware-toml.md#type--pitchbend-aftertouch-or-program) or [how hard a pad is hit](../reference/hardware-toml.md#type--note), or one wired to the Pi, such as a [potentiometer](../hardware/mcp3008.md), a [switch](../hardware/mcp23017.md) or an [encoder](../hardware/encoders.md). To find the CC of a knob, see [Which CC does my knob send?](troubleshooting.md#which-cc-does-my-knob-send)

## 2. Give the patch a parameter
In the patch, `"$chord"` stands for the value of the parameter:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
chord = { type = "selector", options = [[0, 4, 7], [0, 3, 7], [0, 4, 7, 10]], default = 0 }

[[flows]]
from = "keys"
through = [{ node = "chord", intervals = "$chord" }]
to = "out"
```

Four types of parameter can follow a control directly:
- `unipolar`, for a quantity from 0 to 1, such as a velocity;
- `bipolar`, for a quantity from -1 to 1, such as an end of [`range`](../nodes/range.md);
- `on_off`, for a setting that is `true` or `false`, such as `hold` of the [`arpeggiator`](../nodes/arpeggiator.md#hold). A button is on while it is down, or changes at each press with [`toggle`](../reference/hardware-toml.md#toggle);
- `selector`, to choose among `options`, such as chords or the semitones of [`transpose`](../nodes/transpose.md). The travel of the knob is divided into that many equal zones.

A `duration`, such as the time of an echo, needs a flow with [`to_duration`](../nodes/to_duration.md).

## 3. Connect them
In `setup.toml`, write the name of the control in place of a value:

```toml
[[routes]]
from = "keyboard"
use = "chords"
params = { chord = "chord_knob" }
to = "synth"
```

`params = { chord = 1 }` would choose the second chord once and for all.

## Adjust what the knob does
A parameter takes the value of its control as it is. To change it on the way, for example to use only a part of the travel, make the control an input of the patch, with a flow that ends in the parameter:

```toml
[inputs]
keys = "midi"
amount = { type = "unipolar", optional = true }

[outputs]
out = "midi"

[params]
softest = { type = "unipolar", default = 0 }
loudest = { type = "unipolar", default = 1 }

[[flows]]
from = "amount"
through = [{ node = "range", out = [0, 0.7] }]
to = "$softest"

[[flows]]
from = "amount"
through = [{ node = "range", out = [1, 0.7] }]
to = "$loudest"

[[flows]]
from = "keys"
through = [{ node = "velocity", out = ["$softest", "$loudest"] }]
to = "out"
```

Here, one knob brings soft and loud notes closer together: at the end of its travel, they all have the same velocity. It is connected as an input, and not in `params`:

```toml
[[routes]]
use = "even"
inputs = { keys = "keyboard", amount = "even_knob" }
to = "synth"
```

This is the example `16-dynamics`. Such a flow can use any node except [`delay`](../nodes/delay.md) and [`arpeggiator`](../nodes/arpeggiator.md), and [several controls](combine-controls.md#set-a-parameter-with-the-result). [The reference](../reference/patch-toml.md#flows-that-set-a-parameter) gives its rules.

A key can move a parameter too, with an [`envelope`](../nodes/envelope.md#move-a-setting): it goes up and comes back by itself. An [`lfo`](../nodes/lfo.md#move-a-setting) moves one all the time.

A parameter sends nothing when it changes. For a value that must be sent at once, or added to others, use a [signal](combine-controls.md#signal-or-parameter).

## Buttons instead of a knob
Several buttons can choose together, each with its own option. Give them a name in `setup.toml`, with the position of each, counting from 0:

```toml
[selectors]
chord_choice = { button_a = 0, button_b = 2 }

[[routes]]
from = "keyboard"
use = "chords"
params = { chord = "chord_choice" }
to = "synth"
```

Button A plays the first chord of `options`, button B the third. The last button pressed decides; releasing it changes nothing. Each button is an `on_off` input: a [switch](../hardware/mcp23017.md), a CC or a [pad](../reference/hardware-toml.md#type--note). The example `09-buttons` does this. See [`[selectors]`](../reference/setup-toml.md#buttons-that-choose-selectors).

## What to expect
- Turning the knob sends nothing: the next key plays the new chord.
- A key already held is released with the notes it started, so none gets stuck.
- Until the knob has moved, `default` applies: a MIDI controller does not tell its position at startup. A potentiometer wired to the Pi is read at startup.
- In a route, a parameter follows one control. A control can drive several parameters, and be used as an input too.

## Setting or message?
Ask: **if I turn the knob without playing, must a message be sent?**

- **No**: it is a setting, as above.
- **Yes**, for example to change the reverb of the synthesizer: use the knob as the input of a route. To send a value that depends on several knobs, see [Combine several controls](combine-controls.md).

```toml
[[routes]]
from = "reverb_knob"
use = "to_cc"
params = { cc = 91, channel = 1 }
to = "synth"
```
