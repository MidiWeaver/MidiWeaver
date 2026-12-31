# curve

Maps a value through points joined by straight lines. It changes the response of a knob, adds a neutral zone, or turns a `unipolar` into a `bipolar` and the reverse.

**Handles** `unipolar`, `on_off` (read as 0 or 1) and `bipolar`. **Gives** the type received, `unipolar` for an `on_off`, or the type chosen with `as`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `in` | 2 to 16 numbers in increasing order, from 0 to 1, or from -1 to 1 for a `bipolar` | required | no |
| `out` | the result at each point of `in`: as many numbers, usually from 0 to 1, or from -1 to 1 for a `bipolar` result | required | each element |
| `as` | `"unipolar"`, `"bipolar"` | the type received | no |

`in` covers the whole travel: it starts with 0, or -1 for a `bipolar`, and ends with 1.

## Example
A knob that is more precise in the lower half of its travel:

```toml
[inputs]
knob = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "knob"
through = [
  { node = "curve", in = [0, 0.5, 1], out = [0, 0.2, 1] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

Halfway, it gives 0.2; a quarter of the way, 0.1.

| Need | Receives | `in` | `out` | `as` |
|---|---|---|---|---|
| nothing at the start of the travel | `unipolar` | `[0, 0.1, 1]` | `[0, 0, 1]` | – |
| up, then down | `unipolar` | `[0, 0.5, 1]` | `[0, 1, 0]` | – |
| neutral zone around the centre | `bipolar` | `[-1, -0.1, 0.1, 1]` | `[-1, 0, 0, 1]` | – |
| a pan as an ordinary knob | `bipolar` | `[-1, 1]` | `[0, 1]` | `"unipolar"` |
| the same, with 0.2 at the centre | `bipolar` | `[-1, 0, 1]` | `[0, 0.2, 1]` | `"unipolar"` |
| a potentiometer as a pan | `unipolar` | `[0, 0.48, 0.52, 1]` | `[-1, 0, 0, 1]` | `"bipolar"` |

## A potentiometer as a pan
A potentiometer has no notch in the middle, so it rarely stops exactly at the centre. The points 0.48 and 0.52 give it a small neutral zone:

```toml
[inputs]
pot = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "pot"
through = [
  { node = "curve", in = [0, 0.48, 0.52, 1], out = [-1, 0, 0, 1], as = "bipolar" },
  { node = "to_cc", cc = 10, channel = 1 },
]
to = "out"
```

## Good to know
- To only narrow or reverse a movement, [`range`](range.md) is shorter.
- `as` is needed to change the type, because the numbers do not tell: 0.5 is CC 64 as a `unipolar`, and CC 96 as a `bipolar`.
- For a rounder curve, add points. For steps, use [`zones`](zones.md).
- A value received beyond the ends of `in` gives the result of the nearest end.
- As with [`range`](range.md), a result may go beyond the usual values, and a number beyond 10 gives a warning.
