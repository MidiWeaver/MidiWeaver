# lfo

Gives a movement that repeats: a filter that opens and closes, a sound that goes from left to right, a vibrato. LFO means *low-frequency oscillator*. There are two ways to use it:

- **Without `from`**, as the first node of a flow: it runs all the time.
- **With `from`**: [the keys start and stop it](#started-by-the-keys).

**Handles** notes and `on_off`, or nothing in a flow without `from`. **Gives** `unipolar`, or `bipolar` with `type = "bipolar"`. As with [`envelope`](envelope.md), nothing else goes through: the notes need a flow of their own to reach the synthesizer.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `period` | a [duration](../reference/patch-toml.md#durations), 20 ms or more: the time of one cycle | required | yes |
| `shape` | `sine`, `triangle`, `saw`, `square`, `random` or `drift`: see [Shapes](#shapes) | `"sine"` | yes |
| `type` | `unipolar`, from 0 to 1, or `bipolar`, from -1 to 1 around the centre | `"unipolar"` | no |
| `depth` | 0..1: how far it goes. At 0, it does not move | 1 | yes |
| `symmetry` | 0..1: see [Symmetry](#symmetry) | 0.5 | yes |
| `phase` | 0..1: where it begins in the cycle | 0 | yes |
| `retrigger` | `true` or `false`: whether a key begins a new cycle when others are down. Only with `from` | `true` | yes |

`period` can also be a speed: `"2Hz"` makes two cycles per second.

## Example
The filter opens and closes once in each half note:

```toml
[outputs]
out = "midi"

[[flows]]
through = [
  { node = "lfo", period = "1/2" },
  { node = "range", out = [0.3, 0.9] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

[`range`](range.md) chooses the lowest and the highest point. As this patch has no input, its route needs no `from`:

```toml
[[routes]]
use = "wah"
to = "synth"
```

The example `24-lfo` adds a knob for the depth. The guide [Make a movement that repeats](../guides/lfos.md) shows other uses.

## Started by the keys
With a `from`, the movement begins with a key:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "lfo", period = "400ms", retrigger = false },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

- **A key** begins a cycle, at the place that `phase` gives. With `retrigger = false`, only a key pressed when no other is down does: notes that are tied together share the movement.
- **While a key is down**, the movement repeats.
- **When the last key goes up**, the cycle in progress goes to its end, then the movement rests at 0 until the next key. A `sine` or a `triangle` therefore stops without a jump. A very short note gives one whole cycle.
- **The clock does not move it:** the key decides when it begins, even if `period` is a note value. Its length still follows the tempo.
- **`random` and `drift`** have new values for each key.

All the keys share one movement, since a CC acts on a whole channel. A button, a drum pad or an [`arpeggiator`](arpeggiator.md) before it can start it too.

To make the movement come little by little, or fade when the key goes up, move `depth` with an [`envelope`](envelope.md#move-a-setting). The example `25-vibrato` does it.

## Shapes

| `shape` | The movement | Use it for |
|---|---|---|
| `sine` | round, slower at both ends | vibrato, tremolo, filter, pan |
| `triangle` | straight lines up, then down | a regular sweep |
| `saw` | goes up, then falls at once | a movement that starts again on each beat |
| `square` | high, then low, without anything in between | two values in turn |
| `random` | another value for each cycle, by jumps | surprises in rhythm |
| `drift` | goes smoothly from one of these values to the next | a sound that is never quite the same |

```text
sine       _    _          saw       /|  /|  /|
          / \  / \                  / | / | / |
         /   \/   \_               /  |/  |/  |

triangle  /\  /\           square  __    __
         /  \/  \                 |  |__|  |__
```

A `unipolar` movement begins at its lowest point, and a `bipolar` one at its centre, going up. `square` begins high, and `random` and `drift` anywhere.

For a movement that goes down instead, reverse it with `range`: `out = [1, 0]`.

`random` and `drift` are not really drawn at random: the same setup played in the same way gives the same values. Two flows have different ones.

### Symmetry
`symmetry` is the part of the cycle before the highest point:

| `symmetry` | `sine` and `triangle` | `square` |
|---|---|---|
| 0.1 | goes up fast, comes down slowly | high for a tenth of the cycle |
| 0.5 | the same time up and down | high for half of it |
| 0.9 | goes up slowly, comes down fast | high for nine tenths |

It has no effect on the other shapes.

## With the clock
This part is about flows without `from`. If `period` is a note value, it needs a [tempo](../guides/tempo.md).

- **While the clock plays**, the cycles are counted from Start. With `"1/1"`, the movement begins with each bar in 4/4. It stays there even if you change the scene or the period.
- **Otherwise**, it moves at the current tempo, from the moment when it began. This is also the case with a `period` in seconds or in Hz.

Start therefore makes it jump to the beginning of its cycle.

## While you play
Every setting that takes `"$name"` can follow a knob, and counts at the next value, 5 ms later at most. `period` follows a knob through [`to_duration`](to_duration.md).

**A new period does not make it jump:** it goes on from where it is, faster or slower. The exception is an `lfo` that follows the clock, which takes its place in the bar.

| Event | The movement |
|---|---|
| its scene begins | begins, after the [settings](../reference/setup-toml.md) of this scene. With `from`, it waits for a key |
| its scene ends | goes back to 0, its rest, before the settings of the next scene |
| panic | goes back to 0, then begins again. With `from`, it waits for a key |
| the device is unplugged, and no other one holds a key | with `from`, goes back to 0 at once |
| MidiWeaver stops | goes back to 0 |

For `unipolar`, 0 is the lowest point; for `bipolar`, the centre. Outside scenes, a movement without `from` runs from startup.

## Add it to other movements
With `to` a [signal](../reference/patch-toml.md#signals-signals), the movement goes to other flows, which can add it to a knob or to an [`envelope`](envelope.md): see [Add movements with signals](../guides/combine-controls.md#add-movements-with-signals).

## Move a setting
With `to = "$name"`, it moves a [parameter](../reference/patch-toml.md#flows-that-set-a-parameter), so any setting of another node. Nothing is sent. Here, the notes are louder, then softer:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
force = { type = "unipolar", default = 1 }

[[flows]]
through = [
  { node = "lfo", period = "3s" },
  { node = "range", out = [0.3, 1] },
]
to = "$force"

[[flows]]
from = "keys"
through = [{ node = "velocity", out = [0, "$force"] }]
to = "out"
```

Each note takes the value of the moment when it is played, and keeps it.

## Good to know
- It gives a new value every 5 ms, as well as the highest and lowest points of each cycle. A message leaves only if its value changes: about 200 per second for a fast movement.
- **A DIN cable carries about 1000 messages per second.** Five fast movements at the same time fill it, and the notes then come late. A slow one sends much less: a CC only has 128 values. USB has no such limit.
- A [`delay`](delay.md) after it is refused. Without `from`, use `phase`. With `from`, place the `delay` before: it then delays the whole movement.
- At the same instant, the notes go out before the movement, whatever the order of the flows.
- **With a calculation after it**, such as [`mul`](mul.md) or [`sum`](sum.md), moving the other control also sends a value.
- For a single movement, which does not repeat, use [`envelope`](envelope.md#one-shot) with `one_shot`.
- The steps of a CC may be heard on a slow and deep movement: a CC only has 128 values. A pitch bend has 16384.
