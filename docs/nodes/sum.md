# sum

Adds other inputs to the value received.

**Handles** `unipolar`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** `bipolar` if one of the values is `bipolar`, otherwise `unipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `with` | an input of the patch or a [signal](../reference/patch-toml.md#signals-signals), a number, or a list of them | required | no |

Each input of `with` is added. [Combine several controls](../guides/combine-controls.md) explains when a message is sent and what happens at startup.

## Example
A knob for fine adjustments: it adds at most a tenth to the main knob.

```toml
[inputs]
fine = "unipolar"
main = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "fine"
through = [
  { node = "range", out = [0, 0.1] },
  { node = "sum", with = "main" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

| `main` | `fine` | Result |
|---|---|---|
| 0.5 | 0 | 0.5 |
| 0.5 | 1 | 0.6 |
| 1 | 1 | 1.1, sent as 127 |

## Good to know
- With a number instead of an input, it moves the result by the same amount everywhere: `with = 0.1`.
- The result may go beyond 1. It is limited only when it becomes MIDI, so a node such as [`mul`](mul.md) may bring it back first.
- For a result that never exceeds the usual values, see [`avg`](avg.md).
- With a `bipolar`, for example a pan moved by a second knob, 0 stays neutral.
