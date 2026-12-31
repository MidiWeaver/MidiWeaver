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

## Prepare the synthesizer
`[[scenes.<name>.send]]` sends settings when the scene starts: a sound, a volume, an effect. The example `10-settings` does this.

```toml
[[scenes.chorus.send]]
to = "synth"
channel = 1
program = 12
cc = { 7 = 0.8, 10 = -0.5, 64 = false }    # volume, pan, sustain pedal

[[send]]                                   # for all the scenes
to = "synth"
channel = 1
cc = { 91 = 0.3 }                          # reverb
```

The settings reach the synthesizer before the first note of the new scene. [`setup.toml`](../reference/setup-toml.md#settings-to-send-send) lists the keys.

**From a synthesizer's manual.** Programs count from 0: if the first sound is called 1, subtract 1. A sound given as "MSB 63, LSB 2, program 13" is written:

```toml
bank = [63, 2]
program = 12
```

If the manual gives a bank in another way, see [Banks](../nodes/to_program.md#banks).

If the manual gives a value out of 127, divide it: 40 becomes 40 / 127 = 0.315. Three decimals reach every value exactly.

**When they are sent**

| Moment | `[[send]]` | `send` of the active scene |
|---|---|---|
| `midiweaver run` starts | yes | yes |
| The scene changes | no | yes |
| The control of the active scene is pressed again | no | yes |
| An output is unplugged, then plugged in again | yes, to this output | yes, to this output |

- A synthesizer on the DIN output cannot be detected. If you switch it on after MidiWeaver, press the button of the scene again.
- Nothing is sent when a scene ends. If a scene changes a setting, the others must set it too.
- Some synthesizers cut the notes that are sounding when they receive a program.
- If a knob controls the same CC, the value jumps to its position the next time it is turned. To avoid this, add [`pickup = true`](pickup.md) to the knob.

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

**An [endless encoder](encoders.md)** declared as a `selector` goes to the next or the previous scene of this list, one per click. It stops at both ends.

**A [group of buttons](../reference/setup-toml.md#buttons-that-choose-selectors)** is a selector too. Use it when several buttons select the same scene, or when the same choice also drives something else.

**Program changes** can do it too: with an input of type [`program`](../reference/hardware-toml.md#type--pitchbend-aftertouch-or-program) as the selector, program 0 selects the first scene of the list, program 1 the second, and so on.

**From a terminal**, `midiweaver scene chorus` changes the scene of the MidiWeaver that is running.

A knob wired to the Pi is read at startup, so its position decides the first scene rather than `start`.

## Start again after a power cut
By default, MidiWeaver always starts with the scene `start`. To go back to the last active scene instead, add `resume` at the top of `setup.toml`:

```toml
start = "verse"
resume = true
```

This needs MidiWeaver to [start with the Pi](start-with-the-pi.md).

`start` is then used the first time, or if the last scene no longer exists. The settings of the scene are sent as usual.

- The scene is kept in `state.toml`, next to `setup.toml`. Delete this file to begin with `start` again.
- It is written within a second of the change. If the power fails before, the previous scene comes back.
- **Only the scene is kept.** A parameter that follows a MIDI controller has its default value until the control moves. The potentiometers wired to the Pi are read at startup.
- A knob wired to the Pi that chooses the scene still decides: its position counts more than the last scene.
- `midiweaver run --for` neither reads nor writes `state.toml`, so that a test always starts in the same way.
- If the folder is read-only, a message says so and everything else works.

## What happens at the change

| | |
|---|---|
| Routes outside scenes | continue without interruption |
| Routes of the old scene | stop, and receive nothing new |
| Keys and sustain pedal still held | the notes continue; releasing them follows the old route |
| Pitch wheel or aftertouch still held | keeps its last value in the old route, which returns to 0 with the control |
| Parameters that follow a control | take its position at once |
| Potentiometers and selectors used as inputs | send nothing until they are turned |
| The change itself | sends the [settings](#prepare-the-synthesizer) of the new scene, if it has some |

The event that changes the scene is handled by the new scene.

**Only notes, the sustain pedal, the pitch bend and the channel aftertouch are released.** Another CC sent by the old scene, such as an effect turned on by a button still held, keeps its last value in the synthesizer, unless the settings of the new scene change it.

A potentiometer used as a pitch wheel does not come back to the centre by itself: the channel of the old scene stays out of tune until the potentiometer reaches the centre, or until a [panic](../reference/hardware-toml.md#panic).

`midiweaver run` prints the name of the scene at startup and at each change.
