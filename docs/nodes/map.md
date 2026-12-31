# map

Gives a value for each position of a selector, or for on and off.

**Handles** `selector` or `on_off`, as `in` says. **Gives** what `out` says: `selector`, `on_off`, `unipolar` or `bipolar`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `in` | a list of positions, from 0 to 127, or of `true` and `false`, all different | required | no |
| `out` | the result for each of them: as many positions, `true` or `false`, or numbers | required | no |
| `as` | `"unipolar"` or `"bipolar"`: the numbers of `out` are values, not positions | – | no |

The order of `in` does not matter. **What it does not name gives nothing**: the last value stays in place.

## Example
A selector with four positions that sets the volume:

```toml
[inputs]
level = { type = "selector", positions = 4 }

[outputs]
out = "midi"

[[flows]]
from = "level"
through = [
  { node = "map", in = [0, 1, 2, 3], out = [0, 0.4, 0.7, 1], as = "unipolar" },
  { node = "to_cc", cc = 7, channel = 1 },
]
to = "out"
```

| Need | `in` | `out` | `as` |
|---|---|---|---|
| another order | `[0, 1, 2]` | `[2, 0, 1]` | – |
| on in the middle only | `[0, 1, 2]` | `[false, true, false]` | – |
| a button that chooses the position 3 | `[true]` | `[3]` | – |
| the programs 5, 12 and 40 as three positions | `[5, 12, 40]` | `[0, 1, 2]` | – |
| a pan on the left, in the centre or on the right | `[0, 1, 2]` | `[-1, 0, 1]` | `"bipolar"` |

## Good to know
- Positions are counted from 0, as everywhere: `[1, 2, 3]` never gives the first one.
- A position in `in` that the selector does not have is an error. So is one in `out` that the [parameter](../reference/patch-toml.md#parameters-params) or the signal does not have.
- If two positions in a row give `true`, [`to_note`](to_note.md) plays the note twice.
- To only exchange on and off, or to count from the last position, [`invert`](invert.md) is shorter.
