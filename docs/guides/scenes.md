# Use scenes

A scene is a set of routes that are active together, for example one per part of a song. The example `06-scenes` has two.

## Write the scenes
In `setup.toml`:

```toml
start = "verse"

[controls]
scene = { verse = "button_1", chorus = "button_2" }

[[routes]]                    # always active
from = "keyboard"
to = "piano"

[[scenes.verse.routes]]       # only in "verse"
from = "pads"
use = "chord"
to = "synth"

[[scenes.chorus.routes]]      # only in "chorus"
from = "pads"
to = "synth"
```

`start` names the first scene. Routes written outside scenes keep running whatever happens.

## Choose how to change scenes
**One button per scene** goes straight to the one you want. Each button is a [switch](../hardware/mcp23017.md), a CC with the type `on_off`, or a [pad](../reference/hardware-toml.md#type--note). It acts when pressed; releasing it does nothing.

```toml
[controls]
scene = { verse = "button_1", chorus = "button_2" }
```

**One selector** has a position per scene. The same scene may come back. Turning it quickly crosses the scenes in between.

```toml
[controls]
scene = { from = "scene_knob", scenes = ["verse", "chorus", "verse", "bridge"] }
```

**A [group of buttons](../reference/setup-toml.md#buttons-that-choose-selectors)** is a selector too. Use it when several buttons select the same scene, or when the same choice also drives something else.

**Program changes** can do it too: with an input of type [`program`](../reference/hardware-toml.md#type--pitchbend-aftertouch-or-program) as the selector, program 0 selects the first scene of the list, program 1 the second, and so on.

A knob wired to the Pi is read at startup, so its position decides the first scene rather than `start`.

## What happens at the change

| | |
|---|---|
| Routes outside scenes | continue without interruption |
| Routes of the old scene | stop, and receive nothing new |
| Keys and sustain pedal still held | the notes continue; releasing them follows the old route |
| Pitch wheel or aftertouch still held | keeps its last value in the old route, which returns to 0 with the control |
| Parameters that follow a control | take its position at once |
| Potentiometers and selectors used as inputs | send nothing until they are turned |
| The change itself | sends no message |

The event that changes the scene is handled by the new scene.

**Only notes, the sustain pedal, the pitch bend and the channel aftertouch are released.** Another CC sent by the old scene, such as an effect turned on by a button still held, keeps its last value in the synthesizer.

A potentiometer used as a pitch wheel does not come back to the centre by itself: the channel of the old scene stays out of tune until the potentiometer reaches the centre, or until a [panic](../reference/hardware-toml.md#panic).

`midiweaver run` prints the name of the scene at startup and at each change.
