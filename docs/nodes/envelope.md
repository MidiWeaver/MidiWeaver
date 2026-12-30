# envelope

Turns a key or a button into a movement: it rises when the key goes down, and comes back when the key goes up. This movement can open a filter, swell a volume, bend a note, or [change a setting of another node](#move-a-setting).

**Handles** notes and `on_off`. **Gives** `unipolar`. **Nothing else goes through:** the notes, the pedal and the CCs need [a flow of their own](#example) to reach the synthesizer.

```text
1          /\
          /  \
         /    \__________
        /                \
0  ____/                  \____
       attack decay       release
       ^ key down         ^ key up
```

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `attack` | a [duration](../reference/patch-toml.md#durations): the time to go up to 1 | `"0ms"` | yes |
| `decay` | a duration: the time to go down to `sustain` | `"0ms"` | yes |
| `sustain` | 0..1, the level while the key stays down | 1 | yes |
| `release` | a duration: the time to go back to 0 once the key is up | `"0ms"` | yes |
| `velocity` | 0..1, how much a soft note lowers the whole movement: see [Velocity](#velocity) | 0 | yes |
| `retrigger` | `true` or `false`: whether a key starts the attack again when others are down | `true` | yes |
| `one_shot` | `true` or `false`: whether the movement goes on to its end when the key is released: see [One shot](#one-shot) | `false` | yes |

Without any setting, it is 1 while a key is down, and 0 the rest of the time.

## Example
Each key opens the filter of the synthesizer. The first flow sends the notes, the second one the movement:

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
  { node = "envelope", attack = "10ms", decay = "150ms", sustain = 0.4, release = "100ms" },
  { node = "range", out = [0.2, 1] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
```

[`range`](range.md) chooses both ends of the movement: here, the filter never closes below 0.2. The example `22-envelope` adds a knob for the depth. The guide [Make a sound move](../guides/envelopes.md) shows other uses.

## One envelope for all the keys
A CC acts on a whole channel, so all the keys share one envelope:

- **Each key** starts the attack again. With `retrigger = false`, only a key pressed when no other is down does: notes that are tied together make a single movement.
- **The release** begins when the last key goes up.
- **It never jumps.** A new attack starts from the level of the moment, wherever it is.
- **Each phase lasts the time that you wrote**, whatever level it starts from. With `release = "1/4"`, the movement is over exactly one beat after the key.

## Add it to other movements
With `to` a [signal](../reference/patch-toml.md#signals-signals), the movement goes to other flows, which can add it to a knob or to an [`lfo`](lfo.md): see [Add movements with signals](../guides/combine-controls.md#add-movements-with-signals).

## Move a setting
With `to = "$name"`, the movement sets a [parameter](../reference/patch-toml.md#flows-that-set-a-parameter) instead of making a message. Any setting of a node can then move with the keys. Here, an arpeggio fades away while the chord is held:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
force = { type = "unipolar", default = 1 }

[[flows]]
from = "keys"
through = [
  { node = "envelope", decay = "2s", sustain = 0, retrigger = false },
  { node = "range", out = [0.3, 1] },
]
to = "$force"

[[flows]]
from = "keys"
through = [
  { node = "arpeggiator", step = "150ms" },
  { node = "velocity", out = [0, "$force"] },
]
to = "out"
```

- Nothing is sent. A note takes the value of the moment when it is played, and keeps it.
- The parameter is set before the notes of the same instant: the first note already has the level that its key gives.
- Until the first key, the parameter has the value of the route, or its `default`. After that, it goes back to what the flow gives for 0, here 0.3.
- The other nodes of the flow, such as [`to_duration`](to_duration.md), can come after it as usual. An [`arpeggiator`](arpeggiator.md) or a [`delay`](delay.md) cannot be used in such a flow.

The example `23-fading-arpeggio` does this in time with a drum machine.

## Velocity
With `velocity = 0`, the force does not count. With 1, a note played half as hard goes half as high. In between, it counts for a part:

| `velocity` | A note at half force goes up to | A note at full force |
|---|---|---|
| 0 | 1 | 1 |
| 0.5 | 0.75 | 1 |
| 1 | 0.5 | 1 |

`sustain` is lowered in the same way. A button is always at full force.

## One shot
A drum pad sends a very short note. With `one_shot = true`, the release of the key does nothing: the movement goes through the attack, the decay, then the release at once, without staying on `sustain`. A new hit starts it again.

## While you play
| You change | It counts |
|---|---|
| `attack`, `decay` or `release` | from the next phase, so nothing jumps |
| `sustain` | at once, also while a key is down |
| `velocity`, `retrigger` | from the next key |
| `one_shot` | at once |

A duration follows a knob through [`to_duration`](to_duration.md).

| Event | The envelope |
|---|---|
| the scene changes | goes back to 0 at once, before the [settings](../reference/setup-toml.md) of the new scene. The keys that are down do nothing more |
| the device is unplugged, and no other one holds a key | goes back to 0 at once |
| panic, or MidiWeaver stops | goes back to 0 at once |

## Good to know
- It gives a new value every 5 ms, and the end of each phase is always sent. A message leaves only if its value changes: 200 per second at most, which is about a fifth of what a DIN cable can carry.
- Its lines are straight. For a rounder movement, add a [`curve`](curve.md) after it.
- Nothing is sent before the first key. To choose the value at rest from the start, use [`[[send]]`](../guides/scenes.md#prepare-the-synthesizer).
- At the same instant, the notes go out before the movement, whatever the order of the flows.
- **After an [`arpeggiator`](arpeggiator.md)**, each note of the arpeggio moves it.
- **A [`delay`](delay.md)** goes before the envelope, and then delays the whole movement. After it, it is refused.
- **With a calculation after it**, such as [`mul`](mul.md) or [`sum`](sum.md), moving the other control also sends a value, even when no key is down.
- The sustain pedal does not prolong it: only the keys count.
- Several devices in the list of a route share one envelope. Two routes have one each.
