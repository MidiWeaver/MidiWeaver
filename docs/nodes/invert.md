# invert

Turns a control the other way round.

**Handles** `unipolar`, `bipolar`, `on_off` and `selector`. **Gives** the type received. Other values pass unchanged.

It has no settings.

## Example
A pedal that gives its notes the wrong way round, because it closes when the foot is up:

```toml
[inputs]
pedal = "on_off"

[outputs]
out = "midi"

[[flows]]
from = "pedal"
through = [
  { node = "invert" },
  { node = "to_cc", cc = 64, channel = 1 },
]
to = "out"
```

| Type | Received | Result |
|---|---|---|
| `unipolar` | 0.2 | 0.8 |
| `bipolar` | 0.2 | -0.2 |
| `on_off` | on | off |
| `selector` with 4 positions | 0, 1, 2, 3 | 3, 2, 1, 0 |

## Good to know
- For a pedal or a knob that is always the wrong way round, put it in [its description](../reference/hardware-toml.md#change-what-a-control-gives-through) instead of a patch.
- A button then plays its note when it is released, and stops it when it is pressed.
- Unlike [`range`](range.md) with `out = [1, 0]`, it keeps an `on_off`: [`to_note`](to_note.md) still accepts it.
- The centre of a `bipolar` stays at the centre.
- An [encoder](../guides/encoders.md) turns the other way.
