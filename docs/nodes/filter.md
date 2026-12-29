# filter

Keeps the messages that match every setting, and drops the others.

**Handles** `midi`. **Gives** `midi`. Other values pass unchanged.

## Settings
At least one is needed.

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `type` | `"note"`, `"cc"`, `"pitchbend"`, `"program"`, `"aftertouch"` | every type | no |
| `channels` | list of channels, 1..16 | every channel | each element |
| `cc` | list of CC numbers to keep, 0..127; needs `type = "cc"` | every CC | each element |
| `except_cc` | list of CC numbers to drop, 0..127 | none | each element |

## Example
Two flows: the first keeps only the notes of channel 1, the second passes everything but CC 74.

```toml
[inputs]
in = "midi"

[outputs]
notes = "midi"
rest = "midi"

[[flows]]
from = "in"
through = [{ node = "filter", type = "note", channels = [1] }]
to = "notes"

[[flows]]
from = "in"
through = [{ node = "filter", except_cc = [74] }]
to = "rest"
```

## Good to know
- `"note"` keeps note on and note off. `"aftertouch"` keeps channel and polyphonic pressure.
- SysEx, clock and other system messages are dropped too, unless `except_cc` is the only setting: it then lets everything else through.
- `except_cc` cannot be used with `cc`, nor with a `type` other than `"cc"`.
- A list cannot be empty.
