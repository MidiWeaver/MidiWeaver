# to_on_off

Turns a movement into a switch: on from a threshold, off below.

**Handles** `unipolar` and `bipolar`. **Gives** `on_off`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `threshold` | -1..1, where it changes; from 0 for a `unipolar` | 0.5 | yes |
| `margin` | 0..1, how far from the threshold it changes, on both sides | 0.02 | yes |

With the default values, it goes on from 0.52, and off again below 0.48. In between, nothing changes: a control left just on the threshold does not hesitate. The first value ignores the margin, and so do both ends of the travel, which always stay within reach.

**Nothing is given as long as the state is the same.**

## Example
An expression pedal pushed to its end starts an effect, and stops it when it comes back:

```toml
[inputs]
pedal = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "pedal"
through = [
  { node = "to_on_off", threshold = 0.9 },
  { node = "to_cc", cc = 80, channel = 1 },
]
to = "out"
```

| Pedal | 0.5 | 0.95 | 0.89 | 0.8 |
|---|---|---|---|---|
| Sends | 0 | 127 | nothing | 0 |

## Both, either, or not
After a calculation with another input, the threshold combines them:

| On when | Nodes before |
|---|---|
| both controls are beyond the threshold | [`min`](min.md) |
| one of them is | [`max`](max.md) |
| the control is below the threshold | [`range`](range.md) with `out = [1, 0]` |

## Good to know
- For several thresholds, or for other results than on and off, use [`zones`](zones.md).
- From a keyboard, put a [`from_` node](from_cc.md) before. With [`from_velocity`](from_velocity.md), only strong notes give on, and a soft one gives off: the release of the key does nothing.
- If the threshold moves, the state follows at the next movement of the control.
- If it is always the same for this control, put the node in [its description](../reference/hardware-toml.md#change-what-a-control-gives-through) instead of a patch. A control of type `cc` can also be read [as `on_off`](../reference/hardware-toml.md#type--cc), on from 64.
