# System patches

These patches are built into MidiWeaver. They cannot be modified and their names are reserved, so that a shared configuration behaves the same everywhere.

| Patch | Does | Input | Parameters |
|---|---|---|---|
| `thru` | passes everything unchanged; used when a route has no `use` | `midi` | none |
| `set_channel` | changes the channel | `midi` | `channel` |
| `to_cc` | turns a control into a CC | `unipolar` or `on_off` | `cc`, `channel` |
| `to_note` | turns a switch into a note | `on_off` | `note`, `channel`, `velocity` (0.79 by default, about 100 in MIDI) |

Each has a single input and a single output, so `from` and `to` are enough:

```toml
[[routes]]
from = "pot"
use = "to_cc"
params = { cc = 91, channel = 1 }
to = "synth"

[[routes]]
from = "button"
use = "to_note"
params = { note = 36, channel = 10 }
to = "synth"
```

`velocity` can follow a control. The other parameters are fixed. The last three patches contain the [node](../nodes/README.md) of the same name.
