# Nodes

A node is a single operation in a flow of a [patch](../reference/patch-toml.md). It handles some types of value and passes the others unchanged, except `envelope`, `lfo` and `smooth`, which stop them. Those that change a value can also be put [in a control](../reference/hardware-toml.md#change-what-a-control-gives-through), for all the patches at once.

| Node | Does | Handles | Gives |
|---|---|---|---|
| [`filter`](filter.md) | keeps some messages and drops the others | `midi` | `midi` |
| [`set_channel`](set_channel.md) | changes the MIDI channel | `midi` | `midi` |
| [`chord`](chord.md) | plays several notes for each note | notes | notes |
| [`transpose`](transpose.md) | moves notes up or down | `midi` | `midi` |
| [`split`](split.md) | keeps the keys of one zone of the keyboard | `midi` | `midi` |
| [`scale`](scale.md) | keeps notes in a scale | `midi` | `midi` |
| [`velocity`](velocity.md) | changes how hard notes are played | notes | notes |
| [`arpeggiator`](arpeggiator.md) | plays the notes that are held one after the other | notes | notes |
| [`envelope`](envelope.md) | makes a movement when a key goes down, then up | notes, `on_off` | `unipolar` |
| [`lfo`](lfo.md) | makes a movement that repeats, all the time or while a key is down | nothing, or notes and `on_off` | `unipolar`, or `bipolar` |
| [`delay`](delay.md) | holds everything back for a while | all but `duration` | the same |
| [`from_velocity`](from_velocity.md) | takes the velocity of each note | notes | `unipolar` |
| [`from_note`](from_note.md) | takes the pitch of each note | notes | `unipolar` |
| [`from_cc`](from_cc.md) | takes the value of a CC | `midi` | `unipolar` |
| [`from_pitchbend`](from_pitchbend.md) | takes the position of the pitch wheel | `midi` | `bipolar` |
| [`from_aftertouch`](from_aftertouch.md) | takes the pressure on the keys | `midi` | `unipolar` |
| [`range`](range.md) | narrows, stretches or reverses a movement | `unipolar`, `on_off`, `bipolar` | `unipolar`, or `bipolar` for a `bipolar` |
| [`curve`](curve.md) | follows points: other response, neutral zone, change of type | `unipolar`, `on_off`, `bipolar` | the type received, or `as` |
| [`abs`](abs.md) | makes a negative value positive | `unipolar`, `bipolar` | `unipolar` |
| [`invert`](invert.md) | turns a control the other way round | `unipolar`, `bipolar`, `on_off`, `selector` | the type received |
| [`map`](map.md) | gives a value for each position, or for on and off | `selector` or `on_off` | what you choose: `selector`, `on_off`, `unipolar` or `bipolar` |
| [`zones`](zones.md) | thresholds: gives a value for each part of the travel | `unipolar`, `bipolar` | what you choose: `selector`, `on_off`, `unipolar` or `bipolar` |
| [`steps`](steps.md) | makes a value move by regular steps | `unipolar`, `bipolar` | the type received |
| [`smooth`](smooth.md) | makes a value glide to each new one | `unipolar`, `on_off`, `bipolar` | `unipolar`, or `bipolar` for a `bipolar` |
| [`sum`](sum.md) | adds other inputs | `unipolar`, `on_off`, `bipolar` | `unipolar`, or `bipolar` if one of the values is |
| [`diff`](diff.md) | subtracts other inputs | the same | the same |
| [`avg`](avg.md) | makes the average with other inputs | the same | the same |
| [`mul`](mul.md) | multiplies by other inputs | the same | the same |
| [`min`](min.md) | keeps the smallest value | the same | the same |
| [`max`](max.md) | keeps the largest value | the same | the same |
| [`to_cc`](to_cc.md) | makes a CC | `unipolar`, `on_off`, `bipolar` | `midi` |
| [`to_note`](to_note.md) | makes a note | `on_off` | `midi` |
| [`to_pitchbend`](to_pitchbend.md) | makes a pitch bend | `unipolar`, `on_off`, `bipolar` | `midi` |
| [`to_aftertouch`](to_aftertouch.md) | makes a channel aftertouch | `unipolar`, `on_off` | `midi` |
| [`to_program`](to_program.md) | makes a program change | `selector` | `midi` |
| [`to_on_off`](to_on_off.md) | makes a switch: on from a threshold | `unipolar`, `bipolar` | `on_off` |
| [`to_selector`](to_selector.md) | chooses a position, from a value or at each press | `unipolar`, `bipolar`, or `on_off` | `selector` |
| [`to_duration`](to_duration.md) | makes a duration, for a parameter | `unipolar`, `on_off` | `duration` |

A flow that goes to an output must end with MIDI: a control goes through one of the `to_` nodes, except `to_on_off`, `to_selector` and `to_duration`, whose results are for other nodes or for parameters. The `from_` nodes do the reverse: they take a value out of the messages that they name, and let the others through. In a flow that goes to a parameter or to a signal with a value, these others stop at the end.

`sum` to `max` calculate with several inputs of the patch, or with numbers: see [Combine several controls](../guides/combine-controls.md).

## Settings and parameters
Every setting can be written as a value. Most also accept `"$name"`, the value of a parameter of the patch:

| Setting expects | Parameter accepted |
|---|---|
| a channel | `channel`, or `selector` of channels |
| a note | `note`, or `selector` of notes |
| a CC number | `cc`, or `selector` of CC numbers |
| a number from 0 to 1 | `unipolar`, or `selector` of numbers |
| any number, such as `out` | `unipolar`, `bipolar`, or `selector` of numbers |
| a number of semitones | `semitones`, or `selector` of numbers of semitones |
| intervals | `intervals`, or `selector` of lists of intervals |
| a duration | `duration`, or `selector` of durations |
| a choice in a list of words, such as `order` or `shape` | `selector` of these words |
| a number of octaves, hits or steps | `selector` of numbers |
| `true` or `false` | `on_off`, or `selector` of these values |

Through a `unipolar`, `bipolar`, `on_off` or `selector` parameter, a setting can follow a knob: see [Change a setting while playing](../guides/live-control.md).
