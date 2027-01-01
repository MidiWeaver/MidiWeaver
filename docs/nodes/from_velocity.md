# from_velocity

Takes the velocity of each note, as a value that can move something else.

**Handles** notes. **Gives** `unipolar`: 0.0..1.0 for a velocity from 0 to 127. **The notes stop there:** they need a flow of their own to be played. Other messages pass unchanged.

It has no settings.

## Example
The harder a key is hit, the more the filter of the synthesizer opens. The first flow plays the notes, the second one moves the filter:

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
  { node = "filter", type = "note" },
  { node = "from_velocity" },
  { node = "range", out = [0.3, 1] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

[`filter`](filter.md) leaves out the other messages, such as the pedal, which the first flow already sends. The example `28-force-and-sounds` does this too.

## Move a setting
With `to = "$name"`, the value sets a [parameter](../reference/patch-toml.md#flows-that-set-a-parameter). It is set before the notes of the same instant: a note already uses the value that it gives. What is left of the MIDI goes nowhere, so no `filter` is needed.

Here, strong notes are followed by a longer echo:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
time = { type = "duration", default = "200ms" }

[[flows]]
from = "keys"
through = [
  { node = "from_velocity" },
  { node = "to_duration", out = ["50ms", "500ms"] },
]
to = "$time"

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [{ node = "delay", time = "$time" }]
to = "out"
```

## Good to know
- A note off gives nothing: the value stays where the last note has put it. For a movement that goes back to 0, use [`envelope`](envelope.md), which also has a setting `velocity`.
- All the notes move the same value, whatever their channel: the last one wins. To keep one channel, put a [`filter`](filter.md) before.
- Two notes of the same velocity send the same message twice.
- For the velocity of a single pad, a control of type [`note`](../reference/hardware-toml.md#type--note) is simpler.
- To change the velocity of the notes themselves, use [`velocity`](velocity.md).
