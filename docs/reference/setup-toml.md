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
- Every input and output of the patch must be connected, unless it is optional.
- The types must match. The only automatic conversion is from `on_off` to `unipolar`, which gives 0 or 1.
- In a list, the same name twice is an error.
- Only `unipolar`, `bipolar` and `selector` parameters can follow a control. See [Change a setting while playing](../guides/live-control.md).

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
Routes that are active only in this scene, with the same keys. `start = "<name>"`, at the top of the file, names the first scene; it is required as soon as there is one. See [Use scenes](../guides/scenes.md).

## Changing scenes: `[controls]`
`scene` has two forms:

| Form | Controls | Effect |
|---|---|---|
| `{ <scene> = "<input>", ... }` | `on_off` inputs | each selects its scene when it turns on; an input cannot select two scenes |
| `{ from = "<input>", scenes = ["<scene>", ...] }` | one `selector`: an input, or a [group of buttons](#buttons-that-choose-selectors) | each position selects a scene, 2 to 128 positions |

A scene cannot be called `from` or `scenes`. A scene that nothing selects, and that is not the first one, gives a warning.

## Order
Routes run one after the other: first those outside scenes, then those of the active scene, each group in file order. Within a route, flows run in the order of the patch. Everything caused by one event is sent before the next event is handled.

Each flow receives its own copy of the event, so the order does not change *what* is sent. It matters when one message prepares another, such as a program change followed by a note.
