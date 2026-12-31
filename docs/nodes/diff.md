# diff

Subtracts other inputs from the value received.

**Handles** `unipolar`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** `bipolar` if one of the values is `bipolar`, otherwise `unipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `with` | an input of the patch or a [signal](../reference/patch-toml.md#signals-signals), a number, or a list of them | required | no |

Every input of `with` is subtracted from the value received: the order matters. [Combine several controls](../guides/combine-controls.md) explains when a message is sent and what happens at startup.

## Example
The harder the pedal is pressed, the less reverb there is:

```toml
[inputs]
reverb = "unipolar"
pedal = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "reverb"
through = [
  { node = "diff", with = "pedal" },
  { node = "to_cc", cc = 91, channel = 1 },
]
to = "out"
```

| `reverb` | `pedal` | Result |
|---|---|---|
| 0.8 | 0 | 0.8 |
| 0.8 | 0.5 | 0.3 |
| 0.8 | 1 | -0.2, sent as 0 |

## Good to know
- With a number instead of an input, it lowers the result by the same amount everywhere: `with = 0.1`.
- Nothing is sent until the value received is known: there is nothing to subtract from.
- The difference of two `unipolar` values is `unipolar`, even when it is negative. It is limited to 0 when it becomes MIDI.
- For the distance between two controls, whichever is the higher, add [`abs`](abs.md) after it.
- To reduce in proportion instead, reverse the pedal and use [`mul`](mul.md).
