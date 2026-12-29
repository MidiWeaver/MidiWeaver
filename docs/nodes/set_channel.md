# set_channel

Sends every message on one MIDI channel.

**Handles** `midi`. **Gives** `midi`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `channel` | 1..16 | required | yes |

## Example

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
channel = { type = "channel", default = 1 }

[[flows]]
from = "keys"
through = [{ node = "set_channel", channel = "$channel" }]
to = "out"
```

For this alone, the [system patch](../reference/system-patches.md) `set_channel` is enough.

## Good to know
- Messages without a channel, such as SysEx and clock, are not changed.
- If the channel follows a control, a held key is released on the channel where it was played, and its polyphonic aftertouch goes there too.
