# setup.toml

What goes through which patch, and where. The names of devices and controls come from [`hardware.toml`](hardware-toml.md). [Concepts](../concepts.md) explains the model.

## Routes: `[[routes]]`

```toml
[[routes]]
from = "keyboard"
to = "synth"

[[routes]]
use = "chord-bass"
inputs = { keys = ["keyboard", "pads"], knob = "cutoff" }
outputs = { out = "synth" }
params = { chord = "chord_knob", bass_channel = 3 }
```

| Key | Value | Default |
|---|---|---|
| `use` | the name of a [patch](patch-toml.md) or of a [system patch](system-patches.md) | `thru` |
| `from` | an input or a list of inputs, if the patch has a single one | – |
| `to` | an output or a list of outputs, if the patch has a single one | – |
| `inputs` | for each input of the patch, a name or a list of names | – |
| `outputs` | the same for the outputs | – |
| `params` | for each parameter, a value or the name of a control | the defaults of the patch |

- `from` and `inputs` cannot be used together, nor `to` and `outputs`.
- Every input and output of the patch must be connected, unless it is optional. A patch without input, such as one that begins with [`lfo`](../nodes/lfo.md), needs neither `from` nor `inputs`.
- The types must match. The only automatic conversion is from `on_off` to `unipolar`, which gives 0 or 1.
- In a list, the same name twice is an error.
- Only `unipolar`, `bipolar`, `on_off` and `selector` parameters can follow a control. See [Change a setting while playing](../guides/live-control.md).

## Buttons that choose: `[selectors]`
Groups buttons into one `selector`:

```toml
[selectors]
chord_choice = { button_a = 0, button_b = 2, pedal = 2 }
```

Each key is an `on_off` input, and its value is the position it selects, 0..127, counting from 0. The name of the group is then used like an input: for a parameter, as the input of a route, or to change the scene.

- Pressing a button selects its position. Releasing it does nothing.
- Positions may be missing, and several buttons may select the same one.
- A button may belong to several groups, and be used elsewhere too.
- Nothing is selected until a button is pressed: a parameter has its `default`, and an input sends nothing. A switch wired to the Pi that is closed at startup already counts for parameters.
- A position that the patch does not have is an error, and so is a group with the name of an input. A group that nothing uses gives a warning.

## Scenes: `[[scenes.<name>.routes]]`
Routes that are active only in this scene, with the same keys. `start = "<name>"`, at the top of the file, names the first scene; it is required as soon as there is one. With `resume = true`, also at the top, MidiWeaver [starts with the last active scene](../guides/scenes.md#start-again-after-a-power-cut) instead; the default is `false`. See [Use scenes](../guides/scenes.md).

## Settings to send: `[[send]]`
Messages that prepare a device, such as the choice of a sound:

```toml
[[send]]
to = "synth"
channel = 1
cc = { 91 = 0.3 }

[[scenes.chorus.send]]
to = "synth"
channel = 1
bank = [63, 2]
program = 12
cc = { 7 = 0.8 }
```

| Key | Value | Required |
|---|---|---|
| `to` | an output or a list of outputs | yes |
| `channel` | 1..16 | yes |
| `bank` | 0..16383, or a pair such as `[63, 2]`, as in [`to_program`](../nodes/to_program.md#banks) | at least one of the three |
| `program` | 0..127, counting from 0 | |
| `cc` | a table from CC numbers to values | |

Each CC takes a value of its [default type](midi-messages.md#control-changes):

| Default type | Value | Example |
|---|---|---|
| `unipolar` | 0.0..1.0 | `7 = 0.8` |
| `bipolar` | -1.0..1.0, 0.0 being the centre | `10 = -0.5` |
| `on_off` | `true` or `false`; also 0.0..1.0, for a half-pedal | `64 = false` |
| `selector` | an error: CC 0 and 32 are the two parts of `bank` | |
| none | an error: these CCs are not settings | |

- `[[send]]` is sent when the output is connected: at startup, and each time the device is plugged in again.
- `[[scenes.<name>.send]]` is sent at the same moments if the scene is active, after `[[send]]`, and each time a control selects the scene, even if it is already active.
- In each block, the bank comes first (sent as CC 0, then CC 32), then the program, then the other CCs by number. Blocks are sent in file order.
- A scene may have routes, settings, or both.

See [Prepare the synthesizer](../guides/scenes.md#prepare-the-synthesizer).

## Tempo: `[clock]`
The tempo that [note values](patch-toml.md#durations) follow, and the clock that other devices receive:

```toml
[clock]
tempo = { from = "tempo_knob", out = ["60bpm", "180bpm"], default = "120bpm" }
to = ["drums", "synth"]
play = "play_button"
```

| Key | Value | Default |
|---|---|---|
| `tempo` | from `"20bpm"` to `"300bpm"`, or a table to set it with a control; with `from`, the tempo until the clock is received | required |
| `from` | a MIDI input, whose clock gives the tempo | none: MidiWeaver has its own clock |
| `to` | an output or a list of outputs that receive the clock | none: it is not sent |
| `play` | an `on_off` input or control that sends Start, then Stop, in turn; not with `from` | none |

To set the tempo with a control, not with `from`:

| Key of `tempo` | Value | Default |
|---|---|---|
| `from` | a `unipolar` input or control | required |
| `out` | the tempo at both ends of its travel | required |
| `default` | the tempo until it moves | required |

Equal movements multiply the tempo by the same amount, as in [`to_duration`](../nodes/to_duration.md#the-progression). The result is a whole number of beats per minute, except at both ends.


- There is one tempo for the whole setup, whatever the scene.
- A tempo is the duration of a beat, a quarter note. It can therefore be written like any duration, except a note value: `"500ms"` is `"120bpm"`.
- A route that uses note values without `[clock]` is an error. A `[clock]` without `to` gives a warning when nothing uses note values.
- The outputs in `to` receive no other clock: that of the routes is dropped there, with Start, Stop, Continue and the position in the song.

See [Follow a tempo](../guides/tempo.md).

## Changing scenes: `[controls]`
`scene` has two forms:

| Form | Controls | Effect |
|---|---|---|
| `{ <scene> = "<input>", ... }` | `on_off` inputs | each selects its scene when it turns on; an input cannot select two scenes |
| `{ from = "<input>", scenes = ["<scene>", ...] }` | one `selector`: an input, or a [group of buttons](#buttons-that-choose-selectors) | each position selects a scene, 2 to 128 positions |

A scene cannot be called `from` or `scenes`. A scene that nothing selects, and that is not the first one, gives a warning.

## Order
The settings of a scene are sent first.

Routes run one after the other: first those outside scenes, then those of the active scene, each group in file order. Within a route, flows run in the order of the patch. Everything caused by one event is sent before the next event is handled.

Each flow receives its own copy of the event, so the order does not change *what* is sent. It matters when one message prepares another, such as a program change followed by a note.
