# chord

Plays several notes for each note received.

**Handles** notes, on and off. **Gives** notes. Everything else passes unchanged, including the sustain pedal.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `intervals` | list of semitones from the key played, -127..127 | required | yes |

| Chord | `intervals` |
|---|---|
| major | `[0, 4, 7]` |
| minor | `[0, 3, 7]` |
| dominant seventh | `[0, 4, 7, 10]` |
| power chord | `[0, 7]` |
| one octave down, without the key itself | `[-12]` |

## Example

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
chord = { type = "selector", options = [[0, 4, 7], [0, 3, 7]], default = 0 }

[[flows]]
from = "keys"
through = [{ node = "chord", intervals = "$chord" }]
to = "out"
```

## Good to know
- To move notes without adding any, [`transpose`](transpose.md) also moves the polyphonic aftertouch.
- To adapt the chord to a key, place a [`scale`](scale.md#chords-that-follow-the-key) after.
- The key itself only sounds if `0` is in the list.
- Notes outside 0..127 are dropped. The same interval twice is an error.
- Notes keep the channel and the velocity of the key.
- When two chords share a note, it sounds until the last key is released. The synthesizer then gets one note off per note on, 16 at most, in case it started a voice for each.
- If the chord follows a control, a held key is released with the notes it started.
