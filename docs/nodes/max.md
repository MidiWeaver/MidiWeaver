# max

Gives the largest of the value received and other inputs.

**Handles** `unipolar`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** `bipolar` if one of the values is `bipolar`, otherwise `unipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `with` | an input of the patch or a [signal](../reference/patch-toml.md#signals-signals), a number, or a list of them | required | no |

[Combine several controls](../guides/combine-controls.md) explains when a message is sent and what happens at startup.

## Example
A pedal and a knob both open the filter: the one that opens it more decides.

```toml
[inputs]
knob = "unipolar"
pedal = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "knob"
through = [
  { node = "max", with = "pedal" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

| `knob` | `pedal` | Result |
|---|---|---|
| 0.4 | 0 | 0.4 |
| 0.4 | 0.7 | 0.7 |

## Good to know
- With a number instead of an input, the floor is fixed: with `with = 0.2`, the first fifth of the fader does nothing.
- One of the inputs can also be seen as a floor for the other. For a ceiling, use [`min`](min.md).
- A `bipolar` is compared as it is: 0 is larger than -1.
