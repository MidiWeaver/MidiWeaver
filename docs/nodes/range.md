# range

Maps a movement from 0 to 1 onto a smaller one, or reverses it.

**Handles** `numeric` and `on_off`, read as 0 or 1. **Gives** `numeric`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `out` | two numbers from 0 to 1: the results for 0 and for 1 | required | each element |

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

| `out` | Effect |
|---|---|
| `[0.2, 0.8]` | from 20 % to 80 % |
| `[1, 0]` | reversed |
| `[0, 0.5]` | half the travel |

## Good to know
- Values are from 0 to 1, not from 0 to 127: see [Values are normalised](../concepts.md#values-are-normalised). MIDI value 100 is about 0.79.
- After `range`, a switch is a number: `to_note` no longer accepts it.
