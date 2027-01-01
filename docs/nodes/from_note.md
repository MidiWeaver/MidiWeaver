# from_note

Takes the pitch of each note, as a value that can move something else.

**Handles** notes. **Gives** `unipolar`: 0.0..1.0 for the notes 0 to 127. **The notes stop there:** they need a flow of their own to be played. Other messages pass unchanged.

It has no settings.

## Example
Many synthesizers can open their filter with high notes. This does it for one that cannot, between C2 (36) and C7 (96):

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "from_note" },
  { node = "curve", in = [0, 0.283, 0.756, 1], out = [0.2, 0.2, 1, 1] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

[`curve`](curve.md) chooses the part of the keyboard that counts: 36 / 127 is 0.283, and 96 / 127 is 0.756. [`filter`](filter.md) leaves out the other messages, which the first flow already sends.

## Good to know
- A note off gives nothing: the value stays where the last note has put it.
- All the notes move the same value, whatever their channel: the last one wins. In a chord, this is the last key that goes down.
- With `to = "$name"`, the value sets a [parameter](../reference/patch-toml.md#flows-that-set-a-parameter), before the note itself is played.
- To move the notes themselves, use [`transpose`](transpose.md) or [`scale`](scale.md).
