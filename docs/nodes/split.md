# split

Keeps the keys of one zone of the keyboard.

**Handles** `midi`: notes and polyphonic aftertouch. **Gives** `midi`. Everything else passes unchanged, including the sustain pedal and the pitch wheel.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `first` | 0..127, the first note of the zone | the lowest | yes |
| `below` | 0..127, the first note **after** the zone | none: up to the highest | yes |

At least one of them is required. Notes are numbers, 60 being middle C, called C3 or C4 depending on the brand.

| Zone | Settings |
|---|---|
| left of middle C | `below = 60` |
| middle C and everything on its right | `first = 60` |
| from 48 to 71 | `first = 48, below = 72` |

The same number ends one zone and starts the next, so there is no gap and no key that plays both.

## Example
One flow for each zone. The left hand plays a bass on another channel, an octave lower, as in the example `08-split`:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
point = { type = "note", default = 60 }

# Left hand
[[flows]]
from = "keys"
through = [
  { node = "split", below = "$point" },
  { node = "transpose", semitones = -12 },
  { node = "set_channel", channel = 2 },
]
to = "out"

# Right hand
[[flows]]
from = "keys"
through = [{ node = "split", first = "$point" }]
to = "out"
```

A single parameter moves the split point for both hands. To move it while playing, make it a `selector` of notes, such as `{ type = "selector", options = [48, 60, 72], default = 1 }`: see [Change a setting while playing](../guides/live-control.md).

## Good to know
- The pedal, the wheels and the other controls act on every zone. To keep the sustain pedal away from the bass, add `{ node = "filter", except_cc = [64] }` to its flow.
- To drop them all, use a [`filter`](filter.md) with `type = "note"` as well.
- `split` looks at the note it receives: place it before [`transpose`](transpose.md) to think in keys of the keyboard.
- Zones may overlap: both flows then play the shared keys.
- If the split point follows a control, a held key stays in its zone until it is released, and so does its polyphonic aftertouch.
- `first` must be lower than `below`. If they follow controls that cross, the zone is empty.
- The clock and SysEx are sent once to each output, whatever the number of zones.
