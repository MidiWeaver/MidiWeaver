# to_cc

Turns a control into a Control Change message.

**Handles** `unipolar`, `on_off` and `bipolar`. **Gives** `midi`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `cc` | 0..127 | required | yes |
| `channel` | 1..16 | required | yes |

[MIDI messages](../reference/midi-messages.md#control-changes) lists the usual numbers.

| Receives | Sends |
|---|---|
| `unipolar` 0.0..1.0 | 0..127 |
| `on_off` | 0 or 127 |
| `bipolar` -1.0..1.0 | 0..127, 64 being the centre |

## Example

```toml
[inputs]
knob = "unipolar"

[outputs]
out = "midi"

[params]
channel = { type = "channel", default = 1 }

[[flows]]
from = "knob"
through = [{ node = "to_cc", cc = 91, channel = "$channel" }]
to = "out"
```

For this alone, the [system patch](../reference/system-patches.md) `to_cc` is enough.

## Good to know
A value beyond its usual range is limited: a `unipolar` above 1 gives 127.

A potentiometer sends a CC only when the MIDI value changes and the pot has moved by at least its `deadband`: see [MCP3008](../hardware/mcp3008.md#configuration).
