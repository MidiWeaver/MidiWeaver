# avg

Gives the average of the value received and other inputs.

**Handles** `unipolar`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** `bipolar` if one of the values is `bipolar`, otherwise `unipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `with` | an input of the patch or a [signal](../reference/patch-toml.md#signals-signals), a number, or a list of them | required | no |

All the values count equally. [Combine several controls](../guides/combine-controls.md) explains when a message is sent and what happens at startup.

## Example
Two players share one setting:

```toml
[inputs]
left = "unipolar"
right = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "left"
through = [
  { node = "avg", with = "right" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

| `left` | `right` | Result |
|---|---|---|
| 1 | 0 | 0.5 |
| 1 | 0.5 | 0.75 |
| 1 | not known yet | 1 |

## Good to know
- With a number instead of an input, the control only goes half of the way around it: with `with = 0.5`, the result goes from 0.25 to 0.75.
- With a list, the average is made at once: `with = ["b", "c"]` gives a third to each. Two `avg` in a row would not.
- To give more weight to one input, use [`range`](range.md) and [`sum`](sum.md).
