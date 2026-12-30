# abs

Makes a negative value positive: it says how far a control is from its centre, whichever way it goes.

**Handles** `bipolar` and `unipolar`. **Gives** `unipolar`. Other values pass unchanged.

It has no settings.

## Example
A pitch wheel that opens the filter in both directions:

```toml
[inputs]
wheel = "bipolar"

[outputs]
out = "midi"

[[flows]]
from = "wheel"
through = [
  { node = "abs" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

| Value received | Result |
|---|---|
| -1 | 1 |
| -0.5 | 0.5 |
| 0 | 0 |
| 0.5 | 0.5 |

## Good to know
- After [`diff`](diff.md), it gives the distance between two controls, whichever is the higher. This is why it also handles a `unipolar`, which `diff` can make negative.
- To keep a single side instead, use [`range`](range.md): `out = [0, 1]` only keeps the upper one.
- A value of a plain knob is never negative: `abs` then changes nothing.
