# smooth

Makes a value glide to each new one instead of jumping.

**Handles** `on_off`, `unipolar` and `bipolar`. **Gives** a `unipolar`, or a `bipolar` if it receives one. Nothing else goes through.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `time` | [a duration](../reference/patch-toml.md#durations), from one value to the next | required | yes |

The value moves in a straight line, and arrives exactly after `time`, whatever the distance. Another value on the way starts a new movement from where it is. MidiWeaver sends a value every 5 ms at most.

## Example
A button that opens the filter in half a second, and closes it in the same way:

```toml
[inputs]
button = "on_off"

[outputs]
out = "midi"

[[flows]]
from = "button"
through = [
  { node = "smooth", time = "500ms" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

## Good to know
- The first value is given at once: nothing tells where it would come from.
- A knob that moves all the time is followed with a delay of about `time`. To hide the steps of a CC, 20 to 50 ms are enough.
- With a note value such as `"1/4"`, a [`[clock]`](../reference/setup-toml.md#tempo-clock) is necessary.
- If `time` changes, the movement in progress keeps its length.
- When the scene ends, or the control is unplugged, the movement stops where it is. What must not stay, such as a pitch bend or a sustain pedal, is released.
- A [`delay`](delay.md) comes before it. What follows it is for values: calculations, [`range`](range.md), [`curve`](curve.md), a `to_` node. An [`envelope`](envelope.md) or an [`lfo`](lfo.md) in the same flow is refused: [put one of them in a signal](../reference/patch-toml.md#signals-signals).
- [`pickup`](../guides/pickup.md) has no effect on a control that goes through it: the value does not jump.
- For a movement that starts by itself at each note, use an [`envelope`](envelope.md).
