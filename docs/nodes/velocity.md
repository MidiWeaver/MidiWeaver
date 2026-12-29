# velocity

Changes how hard notes are played.

**Handles** notes. **Gives** notes. Only note ons change: note offs keep their release velocity, and everything else passes unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `in` | 2 to 16 velocities in increasing order, from 0 to 1 | `[0, 1]` | no |
| `out` | the result at each point of `in`: as many numbers, usually from 0 to 1 | required | each element |

`in` starts with 0 and ends with 1. Between two points, the result follows a straight line, as in [`curve`](curve.md).

| `out`, without `in` | Effect |
|---|---|
| `[0.3, 1]` | soft notes are louder |
| `[0, 0.6]` | everything is played softer |
| `[0.8, 0.8]` | always the same velocity, like an organ |
| `[1, 0]` | reversed: the harder the key is hit, the softer the note |

## Example
A keyboard that is too stiff: a medium touch already plays loud.

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [{ node = "velocity", in = [0, 0.5, 1], out = [0, 0.8, 1] }]
to = "out"
```

With a knob that sets the loudest velocity:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
force = { type = "unipolar", default = 1 }

[[flows]]
from = "keys"
through = [{ node = "velocity", out = [0, "$force"] }]
to = "out"
```

[Change a setting while playing](../guides/live-control.md) shows how to connect the knob.

## Good to know
- Values are from 0 to 1, not from 0 to 127: see [Values are normalised](../concepts.md#values-are-normalised). MIDI velocity 100 is about 0.79. A number beyond 10 gives a warning.
- The velocity sent is never 0, which would mean note off: the lowest is 1. A note is never silenced.
- The result is limited to the MIDI scale after each `velocity` node.
- If a parameter changes, held notes do not: the next ones do.
- For a note made by a switch, [`to_note`](to_note.md) has its own `velocity` setting.
