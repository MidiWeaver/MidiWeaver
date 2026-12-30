# arpeggiator

Plays the notes that are held one after the other, for as long as they are held, or longer with `hold`.

**Handles** notes. **Gives** other notes. The rest, such as the pedal, the pitch bend and the CCs, passes unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `step` | a [duration](../reference/patch-toml.md#durations) of 5 ms or more, such as `"1/16"` or `"150ms"`: the time from one note to the next | required | yes |
| `order` | `"up"`, `"down"`, `"up_down"`, `"up_down_twice"`, `"played"`, `"random"` or `"chord"`: see [Order](#order) | `"up"` | through a `selector` |
| `octaves` | 1..4: see [Octaves](#octaves) | 1 | through a `selector` |
| `gate` | 0..1, the part of the step during which the note sounds | 0.5 | yes |
| `swing` | 0..1, how late every second note comes: see [Swing](#swing) | 0 | yes |
| `hold` | `true` or `false`: whether the arpeggio goes on without the keys: see [Hold](#hold) | `false` | yes |
| `hits` | 0..32, how many steps play in each cycle: see [Rhythm](#rhythm) | every step plays | through a `selector` |
| `steps` | 1..32, how many steps a cycle has; required with `hits` | – | through a `selector` |
| `offset` | 0..31, by how many steps the rhythm is late; needs `hits` | 0 | through a `selector` |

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

`"1/16"` needs a tempo in [`setup.toml`](../reference/setup-toml.md#tempo-clock). The example `20-arpeggiator` adds buttons for the order and for `hold`, and a knob for `gate`; `21-rhythms` plays three rhythms with one chord. The guide [Play arpeggios](../guides/arpeggios.md) shows what this node does with others.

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

## Swing
With `swing`, notes go by pairs, and the second one of each pair is late:

| `swing` | The second note | Sounds |
|---|---|---|
| 0 | exactly in the middle of the pair | regular |
| 0.67 | at two thirds | ternary, as in jazz or a shuffle |
| 1 | at three quarters | as strong as it gets |

The first note of each pair stays in time, so the arpeggio never drifts. While the clock plays, the pairs are counted from Start. `gate` counts up to the next note, late or not: with `gate = 1`, there is still no silence.

With a [rhythm](#rhythm), silent steps count too: a note is late when its step is the second of a pair.

## Rhythm
Without `hits`, every step plays. With it, some steps are silent: `hits` notes are spread as evenly as possible over a cycle of `steps`. This is often called a *Euclidean rhythm*. Here, `x` is a note and `.` a silence:

| `hits` | `steps` | Rhythm |
|---|---|---|
| 3 | 8 | `x..x..x.` |
| 5 | 8 | `x.xx.xx.` |
| 4 | 16 | `x...x...x...x...` |
| 7 | 16 | `x..x.x.x..x.x.x.` |
| 0 | 8 | `........` nothing plays |

A rhythm always begins with a note. `offset` makes it begin later, and what goes past the end comes back at the beginning:

| `offset`, with 3 hits over 8 steps | Rhythm |
|---|---|
| 0 | `x..x..x.` |
| 1 | `.x..x..x` |
| 2 | `x.x..x..` |

- **A silence does not skip a note.** The arpeggio waits for the next step that plays. With C, E and G held, 3 hits over 8 steps give `C..E..G.`, then begin again. With four notes, the chord and the rhythm no longer turn together, and the melody changes at each cycle.
- **`gate` is a part of one step**, silent or not. With `gate = 1`, a note still ends at the next step.
- **The cycle** is counted from Start while the clock plays, and otherwise from the first key. A new chord does not begin it again.
- **`steps` does not have to fit in the bar.** A cycle of 5 or 7 moves against a drum machine that counts in 4.
- **While playing**, `hits` on a knob makes the arpeggio more or less dense. If it goes above `steps`, every step plays. In a file, writing such a number is an error.

## Hold
With `hold = true`, the arpeggio goes on when the keys are released. Many keyboards call this *latch*.

| You | The arpeggio |
|---|---|
| release some keys, or all of them | does not change |
| press a key while another is down | adds its note |
| press a key when all are up | takes this new chord in place of the old one, from its first note, without a break in the rhythm |
| turn `hold` off | only keeps the notes whose keys are down; if there is none, it stops |

To switch it with a button, use a parameter:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
hold = { type = "on_off", default = false }

[[flows]]
from = "keys"
through = [{ node = "arpeggiator", step = "1/16", hold = "$hold" }]
to = "out"
```

Declare the button with [`toggle = true`](../reference/hardware-toml.md#toggle), so that one press turns it on and the next one off.

## When the notes fall
**If the [clock](../guides/tempo.md) plays and `step` is a note value**, the notes fall on the steps counted from Start. The first one waits for the next step. The arpeggio then stays in time with the drum machine, however the keys are pressed. The clock plays after a Start, received from the device in `from` or sent with `play`.

**Otherwise**, the first note comes at once, unless `offset` makes the [rhythm](#rhythm) begin with a silence, and the next ones are counted from the first key. This is always the case when `step` is in ms.

| The clock | The arpeggio |
|---|---|
| starts | begins again from its first note, with the first tick |
| stops | goes on alone at the same tempo, if keys are held |
| continues | goes back in time with the clock, without beginning again |

## While you play
- **A key is pressed or released, others are held:** the arpeggio goes on from the note that it has just played. In `up`, the next one is the first that is higher.
- **The last key is released**, without `hold`: the note that sounds keeps its length, then the arpeggio stops. The next key begins a new one.
- **Velocity:** each note takes that of its key, in every octave.
- **A setting changes:** the new value counts from the next note. The arpeggio does not begin again.

| Event | The arpeggio |
|---|---|
| the scene changes | stops after the note that sounds, even with `hold`. Its keys do nothing more, even if the scene comes back while they are held |
| the device is unplugged | stops at once, unless keys of another device are held |
| panic, or MidiWeaver stops | stops at once |

## Good to know
- A flow can only have one `arpeggiator`.
- Several devices in the list of a route share one arpeggio. Two routes have one each: see [Concepts](../concepts.md#several-devices).
- With `order = "chord"` and no clock, the first step only has the first key: a hand never presses all of them at the same instant. The others come at the next step. A [`chord`](chord.md) before, or a clock that plays, avoids this.
- To play the same arpeggio in several flows, even with `random`, send it to a [signal](../guides/arpeggios.md#the-same-arpeggio-on-two-synthesizers).
- `random` always gives the same notes for the same events: this is what makes a problem possible to find again.
- 128 notes can be held. Beyond that, new ones are ignored.
