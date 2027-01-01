# steps

Makes a value move by regular steps, instead of continuously.

**Handles** `unipolar` and `bipolar`. **Gives** the type received. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `count` | 2..128, how many values there are, both ends included | required | yes |

The travel is divided into as many equal parts, and each part gives one value. **Nothing is given as long as the value is the same.**

| `count` | Values of a `unipolar` | Values of a `bipolar` |
|---|---|---|
| 2 | 0, 1 | -1, 1 |
| 3 | 0, 0.5, 1 | -1, 0, 1 |
| 5 | 0, 0.25, 0.5, 0.75, 1 | -1, -0.5, 0, 0.5, 1 |

Choose an odd number for a `bipolar`: an even one has no centre.

## Example
A knob that jumps between five settings of the resonance, easy to find again on stage:

```toml
[inputs]
knob = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "knob"
through = [
  { node = "steps", count = 5 },
  { node = "to_cc", cc = 71, channel = 1 },
]
to = "out"
```

After an [`lfo`](lfo.md), it turns a smooth wave into a staircase.

## Good to know
- For steps within another range, put [`range`](range.md) after it, not before.
- For values that are not regular, use [`zones`](zones.md).
- To choose among positions, such as sounds, use [`to_selector`](to_selector.md).
- If `count` changes, the value follows at the next movement of the control.
