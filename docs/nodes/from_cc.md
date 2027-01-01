# from_cc

Takes the value of a Control Change, to change it or to move something else with it.

**Handles** the CC that you name. **Gives** `unipolar`: 0.0..1.0 for a value from 0 to 127. Other messages pass unchanged, including the other CCs.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `cc` | 0..127 | required | yes |
| `channel` | 1..16 | all the channels | yes |

[MIDI messages](../reference/midi-messages.md#control-changes) lists the usual numbers.

## Example
The modulation wheel opens the filter instead, and never closes it below 0.2. Everything else goes through, in a single flow:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [
  { node = "from_cc", cc = 1 },
  { node = "range", out = [0.2, 1] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

The nodes that come after only change the value: `range` and `to_cc` let the notes pass.

## Here or in the description of the control
A control of type [`cc`](../reference/hardware-toml.md#type--cc) reads the same message. Choose:

- **the control**, for a knob that has its own place in the setup, can be connected to several patches, or has settings such as `pickup`;
- **`from_cc`**, for a message that belongs to what the patch receives, when the rest of the keyboard goes through the same flow.

## Good to know
- The channel of the message is not kept: [`to_cc`](to_cc.md) gives the new one.
- With `to = "$name"`, the value sets a [parameter](../reference/patch-toml.md#flows-that-set-a-parameter). What is left of the MIDI goes nowhere.
- Several `from_` nodes can follow one another in a flow. Each one reads its own message, and all of them move the same value.
- A calculation such as [`mul`](mul.md) can add a knob of the patch to it: see [Combine several controls](../guides/combine-controls.md).
- Before an [`envelope`](envelope.md) or an [`lfo`](lfo.md), put a [`filter`](filter.md) with `type = "cc"`: the notes would start it too.
