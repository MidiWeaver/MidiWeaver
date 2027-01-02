# Vocabulary

The words that this documentation uses, in a few lines each. Follow the links for more. To discover how they fit together, read [Concepts](concepts.md) first.

## At a glance

```mermaid
flowchart LR
  device[Device] --> input[Input] --> flow1
  subgraph route[Route: connects devices to a patch]
    subgraph patch[Patch]
      flow1[Flow: nodes in a row] --> signal([Signal]) --> flow2[Flow]
      param([Parameter]) -.-> flow2
    end
  end
  control[Control] -.-> param
  flow2 --> output[Output] --> synth[Synthesizer]
```

## The files and what they contain

| Word | Meaning |
|---|---|
| **configuration** | the folder that MidiWeaver runs: `hardware.toml`, `setup.toml` and the patches |
| **setup** | which device goes through which patch, in [`setup.toml`](reference/setup-toml.md) |
| **patch** | a reusable transformation, which names no device: a file of [`patches/`](reference/patch-toml.md). Not to be confused with the *patch* of a synthesizer, which is one of its sounds |
| **system patch** | a patch that is [built in](reference/system-patches.md), such as `thru`, which changes nothing |
| **contract** | what a patch shows from outside: its inputs, outputs and parameters. The rest can change without breaking the setups that use it |
| **route** | connects devices through a patch, and gives a value to its parameters |
| **scene** | a set of routes that are active together, for example for one part of a song: see [Use scenes](guides/scenes.md) |
| **live**, on stage | the state of the [web page](guides/web.md#live-on-stage) where nothing can be changed by mistake |
| **settings of a scene** | the messages of [`send`](reference/setup-toml.md), which prepare the synthesizers when it starts |

## Inside a patch

| Word | Meaning |
|---|---|
| **input**, **output** | where events enter and leave a patch. A route connects them to devices |
| **flow** | a line of nodes, from one place to another: `from`, `through`, `to` |
| **node** | a single operation in a flow, such as `chord` or `range`: see the [list](nodes/README.md) |
| **setting** | a value written in a node, such as the `time` of a `delay` |
| **parameter** | a setting that has a name, written `"$name"`. A route gives its value, a control or a flow can change it. It sends nothing by itself |
| **signal** | a named place [inside the patch](reference/patch-toml.md#signals-signals), where flows arrive and from which others leave. It carries a value or MIDI messages, and these flows run when something arrives |

**A parameter sets a node, a signal travels between flows.** See [Signal or parameter?](guides/combine-controls.md#signal-or-parameter)

## What travels

| Word | Meaning |
|---|---|
| **event** | something that happens at one instant: a message, a knob that moves, a switch that closes |
| **message** | an event as MIDI writes it: note on, note off, control change… See [MIDI messages](reference/midi-messages.md) |
| **log** | the list of the messages that come in and go out, in the [web page](guides/web.md#log-what-comes-in-and-what-goes-out). It gives the origin of those that no message has just caused: a node, a scene, a panic, an output that is connected, an input that is unplugged |
| **value** | what a control gives: how much, on or off, or which position |
| **type** | what a value means. It decides [what can be connected to what](concepts.md#types) |
| **unipolar** | a number from 0 to 1, which starts from nothing, like a volume |
| **bipolar** | a number from -1 to 1, with a neutral position at 0, like a pan |
| **numeric** | unipolar or bipolar |
| **on_off** | two states, like a switch |
| **selector** | one position out of several, counted from 0 |
| **duration** | a length of time, such as `"300ms"`, `"4Hz"` or `"1/8"` |
| **normalised** | brought to 0..1 or -1..1, instead of the 0..127 of MIDI. [Every quantity is](concepts.md#values-are-normalised) |
| **quantity**, **identifier** | how much, or which one. A velocity is a quantity, a channel is an identifier, which is never normalised |

## Devices and controls

| Word | Meaning |
|---|---|
| **device** | what is connected to the Pi: a keyboard, a controller, a synthesizer, an interface |
| **control** | something that you move: a knob, a fader, a pedal, a button |
| **potentiometer** | a knob or a fader with two ends, which knows its position |
| **encoder** | a knob that [turns without end](guides/encoders.md). It only says that it has moved, and by how much |
| **click** | the smallest movement of an encoder |
| **switch** | a button or a pedal wired to the Pi |
| **debounce** | ignoring the very short changes of a switch whose contacts bounce |
| **deadband** | the smallest movement of a potentiometer that counts. It hides the noise |
| **pickup** | making a control wait until it reaches the value in use, to [avoid a jump](guides/pickup.md) |
| **toggle** | making a button change state at each press, instead of being on while it is down |
| **group** | several buttons that act as one selector, in [`[selectors]`](reference/setup-toml.md#buttons-that-choose-selectors) |

## Time

| Word | Meaning |
|---|---|
| **beat** | a quarter note |
| **tempo** | how many beats there are in a minute (bpm): see [Follow a tempo](guides/tempo.md) |
| **note value** | a duration that depends on the tempo: `"1/8"` is an eighth note |
| **clock** | the MIDI messages that keep devices together, 24 per beat, with Start and Stop |
| **tick** | one of these 24 messages |
| **step** | in an [arpeggio](nodes/arpeggiator.md), the time between two notes |
| **gate** | the part of a step during which its note sounds. In modular synthesizers, a gate is also a wire that says whether a key is down |
| **swing** | playing every second step late |

## Movements

| Word | Meaning |
|---|---|
| **movement** | a value that changes by itself. An envelope or an LFO makes one, and [`smooth`](nodes/smooth.md) makes one out of each jump |
| **envelope** | a movement that a key starts: it goes up, stays, then comes back. See [Make a sound move](guides/envelopes.md) |
| **attack**, **decay**, **sustain**, **release** | the four parts of an envelope: the way up, the way down to a level, this level while the key is down, the way back to 0 |
| **LFO** | *low-frequency oscillator*: a [movement that repeats](guides/lfos.md) |
| **cycle** | one whole movement of an LFO, before it repeats |
| **period** | how long a cycle lasts |
| **phase** | where in its cycle an LFO begins |
| **shape** | the drawing of a cycle: `sine`, `square`… |
| **depth** | how far a movement goes |
| **at rest** | the value when nothing moves it: 0 for an envelope or an LFO, the centre for a pitch bend |

## MIDI

| Word | Meaning |
|---|---|
| **channel** | one of the 16 numbers that let several instruments share one cable |
| **CC** | *control change*: the message of a knob or a pedal, with a number, such as 74, and a value |
| **velocity** | how hard a key is pressed |
| **aftertouch** | how hard keys are held down after that |
| **pitch bend** | the message of the pitch wheel |
| **program**, **bank** | the number of a sound, and the group of sounds where it is |
| **panic** | releasing everything that plays, when a note stays stuck |
| **DIN** | the round 5-pin socket of MIDI, before USB |

## For developers

| Word | Meaning |
|---|---|
| **engine** | the part that runs the flows, always one event after the other: see [From a key to a sound](pipeline.md) |
| **agenda** | what `delay` nodes hold back, with the time to resume it |
| **scenario** | a test: a list of events, and what must come out |
