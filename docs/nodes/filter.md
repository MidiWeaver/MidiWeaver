# filter

Keeps some messages and drops the others.

**Handles** `midi`. **Gives** `midi`. Other values pass unchanged.

## Settings
At least one is needed.

| To keep | To drop | Values | `"$name"` |
|---|---|---|---|
| `type` | `except_type` | a type below, or a list of types | no |
| `channels` | `except_channels` | list of channels, 1..16 | each element |
| `cc` | `except_cc` | list of CC numbers, 0..127 | each element |

| Type | Messages |
|---|---|
| `"note"` | note on and note off |
| `"cc"` | CCs, the pedals and the modulation wheel included |
| `"pitchbend"` | pitch bend |
| `"program"` | program change |
| `"aftertouch"` | channel and polyphonic pressure |
| `"clock"` | clock, start, stop, continue, position in the song |
| `"sysex"` | SysEx |

A message passes if it matches **every** setting to keep and **none** of the settings to drop. With only `except_` settings, everything else passes.

## Example
Two flows: the first plays the notes of channel 1 with their sustain pedal, the second passes everything but the pitch wheel and the clock.

```toml
[inputs]
in = "midi"

[outputs]
notes = "midi"
rest = "midi"

[[flows]]
from = "in"
through = [{ node = "filter", type = ["note", "cc"], channels = [1], cc = [64] }]
to = "notes"

[[flows]]
from = "in"
through = [{ node = "filter", except_type = ["pitchbend", "clock"] }]
to = "rest"
```

## Usual filters

| To pass | Write |
|---|---|
| only the notes | `type = "note"` |
| everything but the drums | `except_channels = [10]` |
| everything but the sustain pedal | `except_cc = [64]` |
| everything but the clock and the transport | `except_type = "clock"` |

## Good to know
- `cc` and `except_cc` only concern CCs: with `type = ["note", "cc"]` and `cc = [64]`, every note passes.
- SysEx, clock and other system messages have no channel. `channels` drops them, unless `type` names them. `except_channels` lets them pass.
- MIDI time code, song select, tune request and system reset have no type: `type` always drops them, `except_type` never does.
- `cc` needs `"cc"` in `type`.
- A setting to keep cannot be used with its own `except_`, and a list cannot be empty.
- To leave out the message of a knob or a button that you use as a control, [`exclusive`](../reference/hardware-toml.md#exclusive) is simpler: it applies to all the routes.
- To keep a part of the keyboard, use [`split`](split.md).
