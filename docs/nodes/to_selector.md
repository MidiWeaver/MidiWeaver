# to_selector

Chooses a position: the one that a movement points at, or the next one at each press.

**Handles** `unipolar` and `bipolar`, or `on_off` with `mode = "next"`. **Gives** a `selector`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `positions` | 2..128, how many there are | required | no |
| `mode` | `"value"`: the travel is divided into equal parts, one for each position. `"next"`: each press gives the next position, and the first one comes after the last | `"value"` | no |

Positions are counted from 0. **Nothing is given as long as the position is the same.**

## Example
A single footswitch goes through four sounds:

```toml
[inputs]
foot = "on_off"

[outputs]
out = "midi"

[[flows]]
from = "foot"
through = [
  { node = "to_selector", positions = 4, mode = "next" },
  { node = "to_program", channel = 1 },
]
to = "out"
```

For sounds that do not follow one another, [`map`](map.md) goes in between: `{ node = "map", in = [0, 1, 2, 3], out = [4, 12, 30, 31] }`. The example `28-force-and-sounds` does this.

To go through the values of a setting, the flow sets a `selector` [parameter](../reference/patch-toml.md#flows-that-set-a-parameter):

```toml
[inputs]
foot = "on_off"
keys = "midi"

[outputs]
out = "midi"

[params]
octave = { type = "selector", options = [0, 12, 24], default = 0 }

[[flows]]
from = "foot"
through = [{ node = "to_selector", positions = 3, mode = "next" }]
to = "$octave"

[[flows]]
from = "keys"
through = [{ node = "transpose", semitones = "$octave" }]
to = "out"
```

## Where the next one starts from
- **From the position in use**, wherever it came from: the program that the scene has sent, the value of the parameter in the route, or what another control has chosen. MidiWeaver knows the programs and the CCs that it has sent itself.
- If it does not know any, the first press gives position 0.
- A press only counts in the scene of the route. A latching switch that is already closed at startup has not been pressed.

## Good to know
- Only the press counts: the release gives nothing. With a control that has [`toggle`](../reference/hardware-toml.md#toggle), one press out of two would count.
- A knob connected to an input of type `selector` is already divided into positions, without this node. It is useful after a calculation, after a [`from_` node](from_cc.md), or in the [description of a control](../reference/hardware-toml.md#change-what-a-control-gives-through), where `mode = "next"` is refused.
- For parts of different sizes, use [`zones`](zones.md).
- After this node, a parameter or a signal must have at least as many positions.
