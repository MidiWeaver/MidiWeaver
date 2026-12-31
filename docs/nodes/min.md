# min

Gives the smallest of the value received and other inputs.

**Handles** `unipolar`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** `bipolar` if one of the values is `bipolar`, otherwise `unipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `with` | an input of the patch or a [signal](../reference/patch-toml.md#signals-signals), a number, or a list of them | required | no |

[Combine several controls](../guides/combine-controls.md) explains when a message is sent and what happens at startup.

## Example
A knob sets a ceiling that the fader cannot exceed:

```toml
[inputs]
fader = "unipolar"
ceiling = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "fader"
through = [
  { node = "min", with = "ceiling" },
  { node = "to_cc", cc = 7, channel = 1 },
]
to = "out"
```

| `fader` | `ceiling` | Result |
|---|---|---|
| 0.3 | 0.6 | 0.3 |
| 0.9 | 0.6 | 0.6 |

## Good to know
- With a number instead of an input, the ceiling is fixed: with `with = 0.8`, the last fifth of the fader does nothing.
- Moving the fader above the ceiling sends nothing, because the result does not change.
- For a floor, use [`max`](max.md).
- A `bipolar` is compared as it is: -1 is smaller than 0.
