# to_note

Turns a switch into a note: on when it closes, off when it opens.

**Handles** `on_off`. **Gives** `midi`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `note` | 0..127, 60 being middle C | required | yes |
| `channel` | 1..16 | required | yes |
| `velocity` | 0.0..1.0 | equivalent to 100 in MIDI | yes |

## Example
A pad whose strength follows a knob, if the route connects one to `force`:

```toml
[inputs]
pad = "on_off"

[outputs]
out = "midi"

[params]
note = { type = "note", default = 36 }
force = { type = "unipolar", default = 0.8 }

[[flows]]
from = "pad"
through = [{ node = "to_note", note = "$note", channel = 10, velocity = "$force" }]
to = "out"
```

For a fixed note, the [system patch](../reference/system-patches.md) `to_note` is enough.

## Good to know
- The velocity sent is never 0, which would mean note off: the lowest is 1.
- If a setting changes while the switch is held, opening it still stops the note it started.
