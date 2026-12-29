# setup.toml

What goes through which patch, and where. The names of devices come from [`hardware.toml`](hardware-toml.md). [Concepts](../concepts.md) explains the model.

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

## Scenes: `[[scenes.<name>.routes]]`
Routes that are active only in this scene, with the same keys. `start = "<name>"`, at the top of the file, names the first scene; it is required as soon as there is one. See [Use scenes](../guides/scenes.md).

## Changing scenes: `[controls]`
`scene` has two forms:

| Form | Controls | Effect |
|---|---|---|
| `{ <scene> = "<input>", ... }` | `on_off` inputs | each selects its scene when it turns on; an input cannot select two scenes |
| `{ from = "<input>", scenes = ["<scene>", ...] }` | one `selector` input | each position selects a scene, 2 to 128 positions |

A scene cannot be called `from` or `scenes`. A scene that nothing selects, and that is not the first one, gives a warning.

## Order
Routes run one after the other: first those outside scenes, then those of the active scene, each group in file order. Within a route, flows run in the order of the patch. Everything caused by one event is sent before the next event is handled.

Each flow receives its own copy of the event, so the order does not change *what* is sent. It matters when one message prepares another, such as a program change followed by a note.
