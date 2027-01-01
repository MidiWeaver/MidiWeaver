# zones

Divides the travel of a control into zones, and gives a value when the control enters another one. For a simple threshold, [`to_on_off`](to_on_off.md) is shorter.

**Handles** `unipolar` and `bipolar`. **Gives** what `out` says: `selector`, `on_off`, `unipolar` or `bipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `at` | the borders between the zones: 1 to 127 numbers in increasing order | required | no |
| `out` | the result of each zone, one more than borders: positions from 0 to 127, `true` or `false`, or numbers | required | no |
| `as` | `"unipolar"` or `"bipolar"`: the numbers of `out` are values, not positions | – | no |
| `margin` | from 0 to 1: how far beyond a border the zone changes | 0 | no |

A value equal to a border is in the zone above it. **Nothing is given as long as the result is the same.**

## Example
A continuous pedal used as a sustain pedal, down from 40 % of its travel:

```toml
[inputs]
pedal = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "pedal"
through = [
  { node = "zones", at = [0.4], out = [false, true] },
  { node = "to_cc", cc = 64, channel = 1 },
]
to = "out"
```

| Pedal | 0.2 | 0.5 | 0.8 | 0.6 | 0.3 |
|---|---|---|---|---|---|
| Result | off | on | nothing | nothing | off |

| Need | `at` | `out` | `as` |
|---|---|---|---|
| three programs | `[0.1, 0.7]` | `[0, 1, 2]` | – |
| on in the middle only | `[0.1, 0.7]` | `[false, true, false]` | – |
| a knob that only gives three values | `[0.1, 0.7]` | `[0, 0.5, 1]` | `"unipolar"` |

## A control that hesitates
A pedal left just on a border can go back and forth between two zones. `margin` widens each border on both sides. With `at = [0.4]` and `margin = 0.05`, the pedal is on from 0.45, and off again below 0.35. In between, nothing changes.

The first value ignores the margin, and so do both ends of the travel, which always stay within reach.

A potentiometer wired to the Pi rarely needs it: its [`deadband`](../reference/hardware-toml.md#type--adc) already removes the noise.

## Good to know
- A MIDI controller does not tell the position of its controls: nothing is given before the first movement, and again after the device has been unplugged.
- A potentiometer wired to the Pi is read at startup. If it is already in a zone that gives `true`, this is not a press: no note starts.
- With the velocity of a pad, two strikes in the same zone give a single result. This suits the choice of a sound. To play a note at each strike, read the pad as `on_off`, or add [`release = "zero"`](../reference/hardware-toml.md#type--note).
- Positions are counted from 0, as everywhere: `out = [1, 2, 3]` never gives the first one.
- For a switch or a selector, use [`map`](map.md).
- If the threshold is always the same for this control, put the node in [its description](../reference/hardware-toml.md#change-what-a-control-gives-through) instead of a patch.
