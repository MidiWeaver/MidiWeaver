# delay

Holds back everything it receives, then lets it go on after a set time.

**Handles** `midi`, `unipolar`, `on_off`, `bipolar` and `selector`. **Gives** the same, later. Messages without a channel, such as the clock and SysEx, are not held back: the same message coming directly and late would mix two tempos.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `time` | a [duration](../reference/patch-toml.md#durations) from 0 to 60 s, such as `"300ms"` or `"1/8"` | required | yes |

## Example: an echo
`delay` does not send the original. For an echo, a first flow plays the notes at once, and a second one plays them again:

```toml
[inputs]
keys = "midi"
knob = { type = "unipolar", optional = true }

[outputs]
out = "midi"

[params]
time = { type = "duration", default = "300ms" }

[[flows]]
from = "knob"
through = [{ node = "to_duration", out = ["50ms", "1s"] }]
to = "$time"

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "delay", time = "$time" },
  { node = "velocity", out = [0, 0.6] },
]
to = "out"
```

This is the example `17-echo`. The first flow, with [`to_duration`](to_duration.md), lets a knob set the time. For a second repeat, softer still, add a flow with a longer `delay`.

Only notes have an echo here, thanks to `filter`. Without it, the late values of the pedal and of the pitch wheel would mix with those of the moment.

## Example: an echo in time
With a tempo in [`setup.toml`](../reference/setup-toml.md#tempo-clock), `time` can be a note value, such as `"1/8."` for a dotted eighth note. See [Follow a tempo](../guides/tempo.md) and the example `18-synced-echo`.

## What stays right
- **Each note keeps its length.** Its release waits as long as the note did, even if `time` has changed since. No note stays stuck.
- **A note held by the keyboard and by its echo** stops when both have let it go.
- **When the tempo changes**, what already waits keeps its time. The next notes take the new tempo.
- **When `time` gets shorter**, a new note may come out before older ones, but a CC, a pitch bend or a pedal never does: the old value would come last, and stay.
- **Nodes before `delay` run at once, those after it when the event comes out**, with their settings of that moment.

## When something changes

| Event | What waits in `delay` |
|---|---|
| the scene changes | the notes already played go on to their end; the rest is dropped, except what brings a pedal, a pitch bend or an aftertouch back to 0 |
| the device is unplugged | everything that comes from it is dropped, and its notes stop |
| panic, or MidiWeaver stops | everything is dropped |

If the new scene selects another sound on the same channel, the end of the echo takes this sound.

## Good to know
- Several `delay` in the same flow add up.
- 1024 events can wait, all patches together. A note counts as two, for its start and its end. Beyond that, new notes are ignored with a message, never their releases, and a new CC or pitch bend takes the place of the last one that waits.
- Nodes that read other inputs, such as [`mul`](mul.md) or a [`to_program`](to_program.md#banks) with a `bank` chosen live, must come before `delay`.
- A flow that [sets a parameter](../reference/patch-toml.md#flows-that-set-a-parameter) cannot contain a `delay`, nor can one that goes to a [signal](../reference/patch-toml.md#signals-signals) that carries a value. It can come after any signal, and before one that carries MIDI.
