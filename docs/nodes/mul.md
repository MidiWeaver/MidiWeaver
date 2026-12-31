# mul

Multiplies the value received by other inputs: one control takes a part of another.

**Handles** `unipolar`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** `bipolar` if one of the values is `bipolar`, otherwise `unipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `with` | an input of the patch or a [signal](../reference/patch-toml.md#signals-signals), a number, or a list of them | required | no |

The value received is multiplied by each input of `with`. [Combine several controls](../guides/combine-controls.md) explains when a message is sent and what happens at startup.

## Example
A pedal takes a part of the volume set by a fader, as in the example `07-combine`:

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

| `fader` | `pedal` | Result |
|---|---|---|
| 0.8 | 1 | 0.8 |
| 0.8 | 0.5 | 0.4 |
| 0.8 | 0 | 0 |

## Good to know
- With a number instead of an input, it makes a movement smaller or larger: `with = 0.5` halves it.
- With a `bipolar` and a `unipolar`, the second sets the depth of the first: a knob can decide how far a pitch wheel or a pan goes. At 0, the result stays at the centre.
- With an `on_off`, the switch lets the value through or gives 0.
- Two negative values give a positive one.
- For a fixed factor, use [`range`](range.md): `out = [0, 0.5]` halves the value.
