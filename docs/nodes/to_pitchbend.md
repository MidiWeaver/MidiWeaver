# to_pitchbend

Turns a control into a pitch bend message.

**Handles** `unipolar`, `on_off` and `bipolar`. **Gives** `midi`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `channel` | 1..16 | required | yes |

**0 is always the centre**, where the pitch is not changed:

| Receives | Sends |
|---|---|
| `bipolar` -1.0..1.0 | the whole range, from -8192 to 8191 |
| `unipolar` 0.0..1.0 | from the centre to the top |
| `on_off` | the centre or the top |

How far the pitch goes is a setting of the synthesizer, often two semitones.

## Example
A knob that sets how far the pitch wheel goes:

```toml
[inputs]
wheel = "bipolar"
depth = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "wheel"
through = [
  { node = "mul", with = "depth" },
  { node = "to_pitchbend", channel = 1 },
]
to = "out"
```

A `wheel` is an input of type [`pitchbend`](../reference/hardware-toml.md#type--pitchbend-aftertouch-or-program) in `hardware.toml`. If the keyboard also goes to the synthesizer by another route, its own pitch bend passes there too. In that route, keep only what you need with [`filter`](filter.md), for example one flow with `type = "note"` and one with `type = "cc"`.

## A potentiometer as a pitch wheel
[`curve`](curve.md) turns it into a `bipolar`, with a neutral zone that makes the centre easy to find:

```toml
[inputs]
pot = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "pot"
through = [
  { node = "curve", in = [0, 0.48, 0.52, 1], out = [-1, 0, 0, 1], as = "bipolar" },
  { node = "to_pitchbend", channel = 1 },
]
to = "out"
```

Unlike a wheel, a potentiometer does not come back to the centre by itself. [Scenes](../guides/scenes.md#what-happens-at-the-change) says what it means when the scene changes.

## Good to know
- To bend downwards with a pedal or a button, place [`range`](range.md) before: `out = [0, -1]`.
- The value is sent on 14 bits. The pitch wheel of a keyboard comes out exactly as it went in; a CC only has 128 steps, which may be heard on a wide bend.
- A value beyond its usual range is limited.
- A potentiometer sends a message only when it has moved by at least its [`deadband`](../hardware/mcp3008.md#configuration). The centre and the ends are always reached.
