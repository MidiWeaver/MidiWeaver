# range

Maps a movement onto a smaller one, or reverses it.

**Handles** `numeric`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** `numeric`, or `bipolar` if it receives `bipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `out` | two numbers: the results for both ends of the travel. From 0 to 1, or from -1 to 1 for a `bipolar` | required | each element |

## Example
A knob that only covers the middle of the range:

```toml
[inputs]
knob = "numeric"

[outputs]
out = "midi"

[[flows]]
from = "knob"
through = [
  { node = "range", out = [0.2, 0.8] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

| `out`, for a `numeric` | Effect |
|---|---|
| `[0.2, 0.8]` | from 20 % to 80 % |
| `[1, 0]` | reversed |
| `[0, 0.5]` | half the travel |

## With a bipolar value
**The centre always gives 0.** Each side has its own scale, so a pitch wheel at rest never detunes the synthesizer, and a centred pan stays centred.

| `out`, for a `bipolar` | Effect |
|---|---|
| `[-0.5, 0.5]` | half as strong |
| `[1, -1]` | reversed |
| `[-0.2, 1]` | little effect downwards, full effect upwards |
| `[0, 1]` | only acts upwards |

```toml
[inputs]
wheel = "bipolar"

[outputs]
out = "midi"

[[flows]]
from = "wheel"
through = [
  { node = "range", out = [-0.5, 0.5] },
  { node = "to_cc", cc = 10, channel = 1 },
]
to = "out"
```

## Good to know
- Values are from 0 to 1, not from 0 to 127: see [Values are normalised](../concepts.md#values-are-normalised). MIDI value 100 is about 0.79.
- A negative number is an error if the value received is not `bipolar`. To turn a `numeric` into a `bipolar`, or the reverse, use [`curve`](curve.md).
- After `range`, a switch is a number: `to_note` no longer accepts it.
