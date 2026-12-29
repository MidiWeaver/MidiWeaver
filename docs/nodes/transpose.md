# transpose

Moves notes up or down.

**Handles** `midi`: notes and polyphonic aftertouch. **Gives** `midi`. Everything else passes unchanged, including the sustain pedal and the pitch wheel.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `semitones` | -127..127 | required | yes |

| Interval | `semitones` |
|---|---|
| one octave down | `-12` |
| one octave up | `12` |
| a fifth up | `7` |

## Example
A knob or a button chooses the octave:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
octave = { type = "selector", options = [-12, 0, 12], default = 1 }

[[flows]]
from = "keys"
through = [{ node = "transpose", semitones = "$octave" }]
to = "out"
```

[Change a setting while playing](../guides/live-control.md) shows how to connect the control. For a value that each route chooses once and for all, use a parameter of type `semitones`.

## Good to know
- Notes outside 0..127 are dropped. They are not moved to another octave.
- To move only one part of the keyboard, place a [`split`](split.md) before.
- If the transposition follows a control, a held key keeps its note until it is released, and so does its polyphonic aftertouch. The next key takes the new transposition.
- Notes are moved on every channel. A drum machine would play other sounds: use a [`filter`](filter.md) with `except_channels = [10]` before, and another flow for the drums.
- To play the original note as well, use [`chord`](chord.md): `intervals = [0, 12]`.
