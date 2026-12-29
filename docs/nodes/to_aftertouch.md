# to_aftertouch

Turns a control into channel aftertouch, also called channel pressure: one value for all the keys.

**Handles** `unipolar` and `on_off`. **Gives** `midi`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `channel` | 1..16 | required | yes |

| Receives | Sends |
|---|---|
| `unipolar` 0.0..1.0 | 0..127 |
| `on_off` | 0 or 127 |

## Example
A pedal replaces the aftertouch that the keyboard does not have:

```toml
[inputs]
pedal = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "pedal"
through = [{ node = "to_aftertouch", channel = 1 }]
to = "out"
```

## Good to know
- A `bipolar` is an error, because aftertouch has no centre: half of the travel would be lost. Convert it with [`curve`](curve.md) and `as = "unipolar"`.
- Polyphonic aftertouch, which has one value for each key, cannot be made from a control.
- A value beyond its usual range is limited: above 1, it gives 127.
- A potentiometer sends a message only when the MIDI value changes and it has moved by at least its [`deadband`](../hardware/mcp3008.md#configuration).
