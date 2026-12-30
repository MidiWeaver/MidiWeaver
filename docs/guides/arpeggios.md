# Play arpeggios

An arpeggio plays the notes of a chord one after the other. The node [`arpeggiator`](../nodes/arpeggiator.md) does this with the keys that you hold. Its page gives all its settings; this one shows how to use it, and what it does with other nodes.

The example `20-arpeggiator` follows a drum machine, with buttons for the order of the notes and a knob for their length.

## 1. Switch off the one of the keyboard
Many keyboards have their own arpeggiator, such as the MPK mini or the KeyStep. If both are on, MidiWeaver receives notes that already come one after the other, and has no chord to work on. Switch off that of the keyboard: you can then use the settings below, in time with everything else.

## 2. Give a tempo
In `setup.toml`:

```toml
[clock]
from = "drums"          # or without this line, to use our own tempo
tempo = "120bpm"
```

When the drum machine plays, the notes fall exactly on its steps. When it does not, the arpeggio begins with the first key. See [Follow a tempo](tempo.md).

## 3. Write the patch
```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[params]
step = { type = "selector", options = ["1/4", "1/8", "1/8t", "1/16"], default = 3 }
order = { type = "selector", options = ["up", "down", "up_down", "random"], default = 0 }
octaves = { type = "selector", options = [1, 2, 3], default = 0 }
gate = { type = "unipolar", default = 0.5 }

[[flows]]
from = "keys"
through = [
  { node = "arpeggiator", step = "$step", order = "$order", octaves = "$octaves", gate = "$gate" },
]
to = "out"
```

Each parameter can stay as it is, be set in the route, or [follow a control](live-control.md). A `selector` follows a knob declared `as = "selector"`, or a [group of buttons](../reference/setup-toml.md#buttons-that-choose-selectors).

## Ideas
Nodes before the arpeggiator change the chord that it receives. Nodes after it change each note that it plays.

### A whole arpeggio from one key
[`chord`](../nodes/chord.md) before makes a chord of each key:

```toml
through = [
  { node = "chord", intervals = [0, 4, 7] },
  { node = "arpeggiator", step = "1/16", octaves = 2 },
]
```

### Chords that stay in the key
With the patch above, every chord is major, and some have notes outside the key of the song. [`scale`](../nodes/scale.md) moves these notes: in C major, the D key then gives D minor, as expected.

```toml
through = [
  { node = "chord", intervals = [0, 4, 7] },
  { node = "scale", root = 0, intervals = [0, 2, 4, 5, 7, 9, 11] },
  { node = "arpeggiator", step = "1/16" },
]
```

After the arpeggiator, `scale` gives nearly the same result. Before is better: two notes that become the same one are then played once.

### Go down instead of up
`octaves` only adds higher notes. To add the octave below, move the keys down first with [`transpose`](../nodes/transpose.md):

```toml
through = [
  { node = "transpose", semitones = -12 },
  { node = "arpeggiator", step = "1/16", octaves = 2 },
]
```

### An echo
A [`delay`](../nodes/delay.md) after, in a second flow, repeats each note. This arpeggio of eighth notes has a softer echo between them:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [{ node = "arpeggiator", step = "1/8" }]
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "arpeggiator", step = "1/8" },
  { node = "delay", time = "1/8." },
  { node = "velocity", out = [0, 0.5] },
]
to = "out"
```

Both arpeggiators receive the same keys and play the same notes, except with `random`: each one draws its own.

### The same force for every note
Each note takes the velocity of its key. For a regular arpeggio, like that of a machine, add a [`velocity`](../nodes/velocity.md) whose two ends are the same:

```toml
through = [
  { node = "arpeggiator", step = "1/16" },
  { node = "velocity", out = [0.8, 0.8] },
]
```

### Several rhythms at once
Each flow has its own arpeggiator. Two flows with different steps make a polyrhythm. Here, three notes against two, an octave apart:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [{ node = "arpeggiator", step = "1/8" }]
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "arpeggiator", step = "1/8t", order = "down" },
  { node = "transpose", semitones = 12 },
]
to = "out"
```

`filter` keeps only the notes in the second flow, so that the pedal and the CCs are not sent twice. With two outputs or two channels, each layer can have its own sound.

### Play along with it
The keys held for the arpeggio are not heard by themselves. To play a melody at the same time, [`split`](../nodes/split.md) the keyboard: the left hand holds the chord, the right hand plays.

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
through = [
  { node = "split", below = 60 },
  { node = "arpeggiator", step = "1/16", octaves = 2 },
]
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "split", first = 60 },
]
to = "out"
```

### Two keyboards
| In `setup.toml` | Result |
|---|---|
| one route, `from = ["keyboard_a", "keyboard_b"]` | a single arpeggio, with the notes of both |
| two routes | two arpeggios, one per keyboard |

## If something is wrong

| You hear | Look at |
|---|---|
| nothing at the first key, then the arpeggio | the clock plays: the first note waits for the next step |
| an arpeggio that is not in time with the drum machine | its Start was not received. Stop it and start it again: a device that already played when MidiWeaver started gives its tempo, but not where its bar begins |
| notes in no clear order | the arpeggiator of the keyboard is on too |
| too many notes at once | the keys also go to the synthesizer through another route, or the synthesizer plays its own keyboard: see *Local Control* in its manual |
