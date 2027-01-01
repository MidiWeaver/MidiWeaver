# from_aftertouch

Takes the pressure on the keys, to change it or to move something else with it.

**Handles** channel aftertouch. **Gives** `unipolar`: 0.0..1.0 for a pressure from 0 to 127. Other messages pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `channel` | 1..16 | all the channels | yes |

## Example
Pressing harder adds vibrato, for a synthesizer that does not do it. The first half of the pressure does nothing, so that playing normally stays without effect:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [
  { node = "from_aftertouch" },
  { node = "curve", in = [0, 0.5, 1], out = [0, 0, 1] },
  { node = "to_cc", cc = 1, channel = 1 },
]
to = "out"
```

## Good to know
- Polyphonic aftertouch passes unchanged: each key has its own pressure, so there is no single value.
- The channel of the message is not kept: the node [`to_cc`](to_cc.md) or [`to_aftertouch`](to_aftertouch.md) gives the new one.
- With `to = "$name"`, the value sets a [parameter](../reference/patch-toml.md#flows-that-set-a-parameter).
- A control of type [`aftertouch`](../reference/hardware-toml.md#type--pitchbend-aftertouch-or-program) reads the same message: see [`from_cc`](from_cc.md#here-or-in-the-description-of-the-control).
