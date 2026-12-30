# arpeggiator

Plays the notes that are held one after the other, for as long as they are held.

**Handles** notes. **Gives** other notes. The rest, such as the pedal, the pitch bend and the CCs, passes unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `step` | a [duration](../reference/patch-toml.md#durations) of 5 ms or more, such as `"1/16"` or `"150ms"`: the time from one note to the next | required | yes |
| `order` | `"up"`, `"down"`, `"up_down"`, `"up_down_twice"`, `"played"`, `"random"` or `"chord"`: see [Order](#order) | `"up"` | through a `selector` |
| `octaves` | 1..4: see [Octaves](#octaves) | 1 | through a `selector` |
| `gate` | 0..1, the part of the step during which the note sounds | 0.5 | yes |

## Example
```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [{ node = "arpeggiator", step = "1/16", order = "up", octaves = 2 }]
to = "out"
```

`"1/16"` needs a tempo in [`setup.toml`](../reference/setup-toml.md#tempo-clock). The example `20-arpeggiator` adds buttons for the order, and a knob for `gate`. The guide [Play arpeggios](../guides/arpeggios.md) shows what this node does with others.

## Order
With C, E and G held:

| `order` | Plays |
|---|---|
| `up` | C E G, C E G… |
| `down` | G E C, G E C… |
| `up_down` | C E G E, C E G E… The notes at both ends are played once |
| `up_down_twice` | C E G G E C, C E G G E C… They are played twice |
| `played` | in the order in which the keys were pressed |
| `random` | any note, but never the same twice in a row if there are several |
| `chord` | C, E and G together at each step |

With three notes, a turn of `up_down` lasts 4 steps, and one of `up_down_twice` lasts 6. Choose the one that falls well in the bar.

## Octaves
`octaves` adds the same notes higher up. It counts the octave that is played: 2 adds one octave. With C3, G3 and E4 held, and `octaves = 2`:

| `order` | Plays |
|---|---|
| `up` | C3 G3 C4 E4 G4 E5: all the notes, from the lowest to the highest |
| `down`, `up_down`, `up_down_twice` | the same notes, in their own direction |
| `played` | with G3 pressed first, then C3, then E4: G3 C3 E4, then G4 C4 E5 |
| `random`, `chord` | among all these notes, or all of them |

- A note obtained twice is played once: C3 and C4 held give C3 C4 C5.
- Notes above 127 do not exist. They are left out, and leave no silence.

## Gate
| `gate` | Notes |
|---|---|
| 0 | as short as possible: 5 ms |
| 0.5 | they sound for half of the step, then there is a silence |
| 1 | each lasts until the next one |

A note always ends before the next one begins.

## When the notes fall
**If the [clock](../guides/tempo.md) plays and `step` is a note value**, the notes fall on the steps counted from Start. The first one waits for the next step. The arpeggio then stays in time with the drum machine, however the keys are pressed. The clock plays after a Start, received from the device in `from` or sent with `play`.

**Otherwise**, the first note comes at once, and the next ones are counted from it. This is always the case when `step` is in ms.

| The clock | The arpeggio |
|---|---|
| starts | begins again from its first note, with the first tick |
| stops | goes on alone at the same tempo, if keys are held |
| continues | goes back in time with the clock, without beginning again |

## While you play
- **A key is pressed or released, others are held:** the arpeggio goes on from the note that it has just played. In `up`, the next one is the first that is higher.
- **The last key is released:** the note that sounds keeps its length, then the arpeggio stops. The next key begins a new one.
- **Velocity:** each note takes that of its key, in every octave.
- **A setting changes:** the new value counts from the next note. The arpeggio does not begin again.

| Event | The arpeggio |
|---|---|
| the scene changes | stops after the note that sounds. Its keys do nothing more, even if the scene comes back while they are held |
| the device is unplugged | stops at once, unless keys of another device are held |
| panic, or MidiWeaver stops | stops at once |

## Good to know
- A flow can only have one `arpeggiator`.
- Several devices in the list of a route share one arpeggio. Two routes have one each: see [Concepts](../concepts.md#several-devices).
- With `order = "chord"` and no clock, the first step only has the first key: a hand never presses all of them at the same instant. The others come at the next step. A [`chord`](chord.md) before, or a clock that plays, avoids this.
- `random` always gives the same notes for the same events: this is what makes a problem possible to find again.
- 128 notes can be held. Beyond that, new ones are ignored.
