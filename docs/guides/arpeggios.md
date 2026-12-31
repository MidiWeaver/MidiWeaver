# Play arpeggios

An arpeggio plays the notes of a chord one after the other. The node [`arpeggiator`](../nodes/arpeggiator.md) does this with the keys that you hold. Its page gives all its settings; this one shows how to use it, and what it does with other nodes.

The example `20-arpeggiator` follows a drum machine, with buttons for the order of the notes, a button to hold them and a knob for their length. The example `21-rhythms` plays a bass, chords and high notes with a single chord, each with its own rhythm. In `27-shared-arpeggio`, two synthesizers play the same random notes.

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
swing = { type = "unipolar", default = 0 }
hold = { type = "on_off", default = false }

[[flows]]
from = "keys"
through = [
  { node = "arpeggiator", step = "$step", order = "$order", octaves = "$octaves", gate = "$gate", swing = "$swing", hold = "$hold" },
]
to = "out"
```

Each parameter can stay as it is, be set in the route, or [follow a control](live-control.md).

## 4. Choose the order with a wheel or buttons
In `options`, each word has a number: its place in the list, counted from 0. Here, `"up"` is 0, `"down"` is 1, and so on. The control gives the number, and the list says what it means. You decide which orders are there, and which one follows which.

| Control | In `hardware.toml` | It chooses |
|---|---|---|
| a wheel that turns without end, with clicks | [`right` and `left`](encoders.md), and `as = "selector"` | the next or the previous one at each click. It stops at both ends of the list |
| a wheel or a knob that sends 0 to 127 | `as = "selector"` | one by zone: its travel is divided into equal parts |
| buttons | [a group](../reference/setup-toml.md#buttons-that-choose-selectors), in `setup.toml` | one by button |

For example, with an endless wheel:

```toml
[inputs.order_wheel]
type = "cc"
source = "controller"
channel = 1
cc = 20
right = 65
left = 63
as = "selector"
```

Then, in the route, `params = { order = "order_wheel" }`. The same goes for `step` and `octaves`.

## Ideas
Nodes before the arpeggiator change the chord that it receives. Nodes after it change each note that it plays.

### Let it play alone
Some keyboards, such as the MPK mini, have a *latch* mode: the arpeggio goes on when the keys are released, until the next chord. This is `hold`. Choose a button of the controller:

```toml
[inputs.hold_button]
type = "cc"
source = "controller"
channel = 1
cc = 35
as = "on_off"
toggle = true           # on at one press, off at the next
```

In the route, `params = { hold = "hold_button" }`. Both hands are then free, for the knobs or for another keyboard.

The sustain pedal can do the same, for as long as it is down: name CC 64 as a control, without `toggle`, and use it for `hold`. Add [`exclusive = true`](../reference/hardware-toml.md#exclusive), so that the synthesizer does not receive the pedal and hold the notes too.

### Make it dance
`swing` delays every second note. Try 0.3 for a light effect, and 0.67 for a ternary rhythm. On a knob, it goes from a machine to a shuffle while you play.

### Leave some silence
An arpeggio that plays on every step is soon tiring. `hits` and `steps` choose how many of them play, and spread them [as evenly as possible](../nodes/arpeggiator.md#rhythm):

```toml
through = [{ node = "arpeggiator", step = "1/16", hits = 7, steps = 16 }]
```

Some to try: 3 over 8, which many dance rhythms use, 5 over 8, which is fuller, or 5 over 16, which is lighter.

To change the density with a knob, declare it in `hardware.toml` with `as = "selector"`, and give the numbers to choose from in the patch:

```toml
[params]
density = { type = "selector", options = [0, 2, 3, 5, 7, 9, 11, 13, 16], default = 4 }
```

With `hits = "$density"`, the knob goes from silence to a note on every step.

### A chord that keeps the rhythm
With `order = "chord"`, all the notes play together. With a rhythm, holding a chord is enough to accompany a song:

```toml
through = [
  { node = "arpeggiator", step = "1/8", order = "chord", hits = 5, steps = 8, gate = 0.3 },
]
```

### Drums
A key held on a drum channel repeats its sound. Hold several with one flow per sound, each with its [`split`](../nodes/split.md) and its own rhythm: the bass drum with 4 over 16, the hi-hat with 7 over 16, the clap with 2 over 16 and `offset = 4`.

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

Both arpeggiators receive the same keys and play the same notes, except with `random`: each one draws its own. The next part shows how to share one.

### The same arpeggio on two synthesizers
A [signal](../reference/patch-toml.md#signals-that-carry-midi) is a named place in the patch. The arpeggio goes there once, and as many flows as you like start from it. This is the example `27-shared-arpeggio`, where the second synthesizer plays an octave lower:

```toml
[inputs]
keys = "midi"

[outputs]
high = "midi"
low = "midi"

[signals]
arpeggio = "midi"

[[flows]]
from = "keys"
through = [{ node = "arpeggiator", step = "1/8", order = "random", octaves = 2 }]
to = "arpeggio"

[[flows]]
from = "arpeggio"
to = "high"

[[flows]]
from = "arpeggio"
through = [{ node = "transpose", semitones = -12 }]
to = "low"
```

```mermaid
flowchart LR
  keys[Keys] --> arp[arpeggiator] --> signal([arpeggio])
  signal --> high[First synthesizer]
  signal --> down[transpose] --> low[Second synthesizer]
```

Each flow can go on in its own way, for example with a `delay` for an echo of random notes. What comes from the keys is written only once: to change the step, there is a single place.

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

Rhythms make the layers answer each other. This is the bass and the chords of the example `21-rhythms`, on two channels:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]                 # x..x..x.
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "arpeggiator", step = "1/8", hits = 3, steps = 8 },
  { node = "transpose", semitones = -12 },
  { node = "set_channel", channel = 1 },
]
to = "out"

[[flows]]                 # ..x...x.
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "arpeggiator", step = "1/8", order = "chord", hits = 2, steps = 8, offset = 2, gate = 0.3 },
  { node = "set_channel", channel = 2 },
]
to = "out"
```

`offset` puts the chords in the silences of the bass. For another feeling, give the layers cycles that are not equally long, such as 8 and 5: they meet again every 40 steps.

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

### Let it fade away
An [`envelope`](../nodes/envelope.md#move-a-setting) can lower the force, shorten the notes or slow the arpeggio down while you hold the chord. See [Make an arpeggio fade](envelopes.md#make-an-arpeggio-fade).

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
| nothing at the first key, without a clock | `offset` makes the rhythm begin with a silence, or `hits` is 0 |
| an arpeggio that does not stop | `hold` is on: press its button again, or [panic](../reference/hardware-toml.md#panic) |
| `hold` that changes every second press only | the button already changes its state by itself: remove `toggle`, or set it to *momentary* in the controller |
| notes in no clear order | the arpeggiator of the keyboard is on too |
| too many notes at once | the keys also go to the synthesizer through another route, or the synthesizer plays its own keyboard: see *Local Control* in its manual |
