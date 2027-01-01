# from_pitchbend

Takes the position of the pitch wheel, to change it or to move something else with it.

**Handles** pitch bend. **Gives** `bipolar`: -1.0..1.0, 0 being the centre. Other messages pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `channel` | 1..16 | all the channels | yes |

## Example
The wheel bends less downwards than upwards. Everything else goes through:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [
  { node = "from_pitchbend" },
  { node = "range", out = [-0.5, 1] },
  { node = "to_pitchbend", channel = 1 },
]
to = "out"
```

With [`abs`](abs.md) then [`to_cc`](to_cc.md), both directions of the wheel open the filter.

## Good to know
- The wheel has 16384 positions. After `to_cc`, a message is only sent when its value changes.
- The channel of the message is not kept: [`to_pitchbend`](to_pitchbend.md) gives the new one.
- With `to = "$name"`, the value sets a `bipolar` [parameter](../reference/patch-toml.md#flows-that-set-a-parameter).
- A control of type [`pitchbend`](../reference/hardware-toml.md#type--pitchbend-aftertouch-or-program) reads the same message, for a wheel with its own place in the setup: see [`from_cc`](from_cc.md#here-or-in-the-description-of-the-control).
