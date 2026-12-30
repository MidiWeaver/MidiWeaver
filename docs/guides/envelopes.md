# Make a sound move

An envelope is a movement that a key starts: it goes up, stays while the key is down, then comes back. Synthesizers have their own for each sound. The node [`envelope`](../nodes/envelope.md) makes one more, for any CC, with a depth and a speed that you can put on knobs. For a movement that repeats by itself, see [Make a movement that repeats](lfos.md).

The example `22-envelope` does the first two uses below.

## Open the filter with each key
The keys go to the synthesizer in one flow, and make the movement in another:

```toml
[inputs]
keys = "midi"
depth = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "envelope", attack = "10ms", decay = "150ms", sustain = 0.4, release = "100ms" },
  { node = "mul", with = "depth" },
  { node = "range", out = [0.2, 1] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

- `envelope` gives a movement between 0 and 1.
- `mul` makes it smaller with a knob. At 0, there is no movement left.
- `range` places it: from 0.2 at rest to 1 at the top.
- `to_cc` sends it. CC 74 is the filter on many synthesizers: see the manual of yours.

To set the filter itself with a knob, and let the envelope add to it, use [`sum`](../nodes/sum.md): `{ node = "sum", with = "filter" }`, without `range`. To add an LFO as well, see [Add movements with signals](combine-controls.md#add-movements-with-signals).

## Make the volume pump
In dance music, the bass drum often lowers the other sounds for a moment. This effect is called *sidechain*. Declare the bass drum in `hardware.toml`:

```toml
[inputs.kick]
type = "note"
source = "drums"
channel = 10
note = 36
```

Then, in the patch, reverse the movement with `range`:

```toml
[inputs]
kick = "on_off"

[outputs]
out = "midi"

[[flows]]
from = "kick"
through = [
  { node = "envelope", decay = "1/8", sustain = 0, one_shot = true },
  { node = "range", out = [1, 0.3] },
  { node = "to_cc", cc = 7, channel = 1 },
]
to = "out"
```

The volume falls to 0.3 at each hit, then comes back in an eighth note. A longer `decay`, such as `"1/4"`, pumps more. `one_shot` is needed because a drum machine releases its notes almost at once.

This flow owns the volume: a knob on the same CC would be overwritten at the next hit. To have both, add the knob with `mul`, after `range`.

## Make an arpeggio fade
An envelope can also move a setting of another node, through a [parameter](live-control.md). Nothing is sent: the next notes take the new value.

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
force = { type = "unipolar", default = 1 }

[[flows]]
from = "keys"
through = [
  { node = "envelope", decay = "1/1", sustain = 0, retrigger = false },
  { node = "range", out = [0.3, 1] },
]
to = "$force"

[[flows]]
from = "keys"
through = [
  { node = "arpeggiator", step = "1/8" },
  { node = "velocity", out = [0, "$force"] },
]
to = "out"
```

The first note is as strong as you play it. The next ones are weaker and weaker, down to 0.3 after a whole note. This is the example `23-fading-arpeggio`.

With `retrigger = false`, the arpeggio only becomes loud again when you release every key, then play. Without it, each key that you add to the chord does it.

The same principle gives other effects. Replace the first flow, and the setting that reads the parameter:

| Effect | In the first flow | Type of the parameter | Setting |
|---|---|---|---|
| an arpeggio that grows louder | `attack = "1/1"`, without `decay` | `unipolar` | `out` of `velocity` |
| notes that become shorter and shorter | `decay = "1/1"`, `sustain = 0` | `unipolar` | `gate` of `arpeggiator` |
| an arpeggio that slows down | `attack = "2s"`, then `to_duration` with `out = ["80ms", "400ms"]` | `duration` | `step` of `arpeggiator` |

## Other ideas

| Effect | How |
|---|---|
| a filter that moves with each note of an arpeggio | `envelope` after [`arpeggiator`](../nodes/arpeggiator.md) |
| a sound that swells | a long `attack` on CC 11, the expression |
| a vibrato that comes after a while | a long `attack` on CC 1, the modulation; or [your own vibrato](lfos.md#add-a-vibrato-to-long-notes) |
| a note that falls when it is released | `release`, then [`curve`](../nodes/curve.md) with `in = [0, 1]` and `out = [-0.2, 0]`, then [`to_pitchbend`](../nodes/to_pitchbend.md) |
| a stronger effect for the notes played harder | `velocity = 1` |
| a movement for the left hand only | [`split`](../nodes/split.md) before |
| a pad that starts a long sweep, on the beat | `one_shot`, and `attack = "4/4"` |

## If something is wrong

| You notice | Look at |
|---|---|
| no notes any more | the notes do not go through `envelope`: they need a flow of their own |
| an arpeggio that does not fade | `sustain` is missing: it is 1 by default |
| no effect | the CC number and the channel; `midiweaver monitor` or `--log-events` shows what is sent |
| the movement stops at once with a drum pad | `one_shot` is missing |
| the sound changes in steps | some synthesizers do not smooth the CCs. A shorter range or a slower movement helps |
