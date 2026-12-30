# Make a movement that repeats

An LFO is a slow movement that repeats: up, down, up again. It runs all the time, or while a key is down. Synthesizers have their own. The node [`lfo`](../nodes/lfo.md) makes one more, for any CC, for the pitch, or for a setting of MidiWeaver. For a single movement for each key, see [Make a sound move](envelopes.md).

## Open and close the filter in rhythm
This is the example `24-lfo`. The patch has no input, since nothing starts the movement:

```toml
[outputs]
out = "midi"

[params]
depth = { type = "unipolar", default = 1 }

[[flows]]
through = [
  { node = "lfo", period = "1/2", depth = "$depth" },
  { node = "range", out = [0.3, 0.9] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

- `lfo` gives a movement between 0 and 1, which takes a half note.
- `range` places it: from 0.3 to 0.9.
- `to_cc` sends it. CC 74 is the filter on many synthesizers: see the manual of yours.

In `setup.toml`, the route gives the output, and a knob for the depth:

```toml
[clock]
from = "drums"
tempo = "120bpm"

[[routes]]
use = "wah"
to = "synth"
params = { depth = "depth_knob" }
```

At depth 0, the filter stays at 0.3, the lowest point. To make it move around the position of a knob instead, choose a small `range` around 0, then add the knob with [`sum`](../nodes/sum.md):

```toml
[inputs]
filter = "unipolar"

[outputs]
out = "midi"

[[flows]]
through = [
  { node = "lfo", period = "1/2" },
  { node = "range", out = [-0.2, 0.2] },
  { node = "sum", with = "filter" },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

To add an envelope as well, so that each key opens the filter further, see [Add movements with signals](combine-controls.md#add-movements-with-signals).

## Add a vibrato to long notes
A singer begins a note straight, then lets it move. This is the example `25-vibrato`:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
depth = { type = "unipolar", default = 0 }

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "envelope", attack = "1s", release = "200ms", retrigger = false },
  { node = "curve", in = [0, 0.4, 1], out = [0, 0, 0.3] },
]
to = "$depth"

[[flows]]
from = "keys"
through = [
  { node = "lfo", period = "180ms", type = "bipolar", depth = "$depth", retrigger = false },
  { node = "to_pitchbend", channel = 1 },
]
to = "out"
```

1. The first flow plays the notes.
2. The second one moves `depth`. The envelope takes 1 s to go up, and [`curve`](../nodes/curve.md) keeps the depth at 0 for the first 0.4 of it. Then it goes up to 0.3, a third of a tone or so each way if the synthesizer bends by two semitones.
3. The third one makes the vibrato, with this depth. As it has a `from`, it begins with the key, so each vibrato starts from the right pitch.

With `retrigger = false` in both, notes that are tied together share one vibrato, which does not stop between them. When every key is up, it fades in 200 ms at most.

The pitch bend moves the whole channel, so all the notes of a chord have the same vibrato. The pitch wheel of the keyboard still works, but during a vibrato both write the same value: the last one wins.

## Which type?

| You move | `type` | Because |
|---|---|---|
| a volume, a filter, an effect | `unipolar` | they start from nothing |
| the pan, the pitch | `bipolar` | they have a centre, where they stay when `depth` is 0 |

## Change the speed with a knob
[`to_duration`](../nodes/to_duration.md) turns the knob into a time, in another flow:

```toml
[inputs]
speed = "unipolar"

[outputs]
out = "midi"

[params]
period = { type = "duration", default = "1s" }

[[flows]]
from = "speed"
through = [{ node = "to_duration", out = ["4s", "100ms"] }]
to = "$period"

[[flows]]
through = [
  { node = "lfo", period = "$period", type = "bipolar", depth = 0.7 },
  { node = "to_cc", cc = 10, channel = 1 },
]
to = "out"
```

The sound goes from left to right, faster and faster as you turn the knob. It never jumps. To choose between note values, use a `selector` parameter, with `options = ["1/1", "1/2", "1/4", "1/8"]`.

## Tips

| You want | How |
|---|---|
| a vibrato with the modulation wheel | `type = "bipolar"`, a `period` such as `"6Hz"`, the wheel on `depth`, then [`to_pitchbend`](../nodes/to_pitchbend.md). Keep `depth` low with a `range` on the wheel |
| your own shape | `shape = "saw"`, then [`curve`](../nodes/curve.md): the points of `in` are moments in the cycle, those of `out` the values |
| steps | the same, with pairs of points that are very close, such as `in = [0, 0.249, 0.25, 1]` and `out = [0, 0, 0.6, 0.6]` |
| two sounds that answer each other | two flows with the same `period`, and `phase = 0.5` in the second one |
| a circle, for example with the pan and the filter | the same, with `phase = 0.25` |
| a filter that opens in a jump, then closes slowly on each beat | `shape = "saw"`, `period = "1/4"`, then `range` with `out = [1, 0.2]` |
| each note with another value | the movement goes to a [parameter](../nodes/lfo.md#move-a-setting): a note takes the value of its moment |
| notes that are never quite as strong | the same, with `shape = "random"` and `period = "50ms"`, to the `out` of [`velocity`](../nodes/velocity.md) |
| another sound for each note | `from` the keys, `shape = "random"` and a long `period`, such as `"10s"`: each key draws a value, until its next cycle |
| a filter that opens and closes once for each note | `from` the keys, and `lfo`: a short note gives one whole cycle |
| a rhythm on a held note | `shape = "square"`, `period = "1/8"`, to the expression, CC 11. `symmetry` makes the sound shorter or longer |
| a movement that is itself moving | a second `lfo`, slower, that goes to the `depth` or the `period` of the first one |

## If something is wrong

| You notice | Look at |
|---|---|
| no notes any more | the notes do not go through `lfo`: they need a flow of their own |
| the movement goes on after the key | it goes to the end of its cycle. For a faster end, move `depth` with an `envelope` |
| no movement | the CC number and the channel; `depth`, if it follows a knob that is at 0; `midiweaver monitor` or `--log-events` shows what is sent |
| "they need a tempo" | a `period` written as a note value needs [`[clock]`](tempo.md) |
| it does not fall on the beat | the clock must play: press Start on the drum machine. With a `from`, the key decides |
| it jumps when the drum machine starts | this is expected: its cycle begins with the bar |
| the notes come late | too many fast movements for a [DIN cable](../nodes/lfo.md#good-to-know) |
| the sound changes in steps | some synthesizers do not smooth the CCs. A shorter range or a slower movement helps |
