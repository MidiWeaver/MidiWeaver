# scale

Keeps notes in a scale: a note outside it moves to the nearest one, so nothing sounds out of key.

**Handles** `midi`: notes and polyphonic aftertouch. **Gives** `midi`. Everything else passes unchanged, including the sustain pedal and the pitch wheel.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `root` | 0..127, the note the scale starts from | required | yes |
| `intervals` | the notes of the scale, in semitones from `root` | required | yes |
| `outside` | `"move"`: to the nearest note of the scale, the lower one if there are two; `"drop"`: removed | `"move"` | no |

**Only the name of `root` counts**, not its octave: 50, 62 and 74 are all D.

| C | C♯ | D | D♯ | E | F | F♯ | G | G♯ | A | A♯ | B |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 60 | 61 | 62 | 63 | 64 | 65 | 66 | 67 | 68 | 69 | 70 | 71 |

| Scale | `intervals` |
|---|---|
| major | `[0, 2, 4, 5, 7, 9, 11]` |
| natural minor | `[0, 2, 3, 5, 7, 8, 10]` |
| harmonic minor | `[0, 2, 3, 5, 7, 8, 11]` |
| major pentatonic | `[0, 2, 4, 7, 9]` |
| minor pentatonic | `[0, 3, 5, 7, 10]` |
| blues | `[0, 3, 5, 6, 7, 10]` |
| Dorian | `[0, 2, 3, 5, 7, 9, 10]` |
| Phrygian | `[0, 1, 3, 5, 7, 8, 10]` |
| Lydian | `[0, 2, 4, 6, 7, 9, 11]` |
| Mixolydian | `[0, 2, 4, 5, 7, 9, 10]` |

## Example
In D, with a knob or a button that chooses between minor and minor pentatonic:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
scale = { type = "selector", options = [[0, 2, 3, 5, 7, 8, 10], [0, 3, 5, 7, 10]], default = 0 }

[[flows]]
from = "keys"
through = [{ node = "scale", root = 62, intervals = "$scale" }]
to = "out"
```

## Chords that follow the key
After [`chord`](chord.md), the same shape becomes major, minor or diminished depending on the key played. In C major, C plays C E G and D plays D F A:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [
  { node = "chord", intervals = [0, 4, 7] },
  { node = "scale", root = 60, intervals = [0, 2, 4, 5, 7, 9, 11] },
]
to = "out"
```

## Good to know
- Two keys may play the same note, such as C and C♯ in C major. It sounds until the last one is released.
- If the scale follows a control, a held key keeps its note until it is released, and so does its polyphonic aftertouch. The next key takes the new scale.
- The pitch wheel still goes between the notes of the scale.
- Notes are moved on every channel. A drum machine would play other sounds: use a [`filter`](filter.md) with `except_channels = [10]` before, and another flow for the drums.
