# Follow a tempo

An echo sounds better when it falls on the beat, and an [arpeggio](arpeggios.md) too, and a drum machine must play at the same speed as the rest. For this, MidiWeaver has one tempo. It can come from a device or be its own, set durations, and go to other devices.

The examples `18-synced-echo`, `20-arpeggiator`, `21-rhythms`, `22-envelope`, `23-fading-arpeggio` and `24-lfo` follow a drum machine, and `19-clock` drives one.

## 1. Give the tempo
In `setup.toml`. There is one tempo for everything:

```toml
[clock]
tempo = "120bpm"
```

If a drum machine, a sequencer or a computer already gives the tempo, follow it instead:

```toml
[clock]
from = "drums"          # the name of a MIDI input
tempo = "120bpm"        # until its clock is received
```

This device must send its MIDI clock: it is often a setting called *Clock*, *Sync* or *MIDI Clock Out*. It needs no route, unless it also sends notes to play.

A knob can also set the tempo, if no device gives it:

```toml
[clock]
tempo = { from = "tempo_knob", out = ["60bpm", "180bpm"], default = "120bpm" }
```

`out` is the tempo at both ends of the knob, and `default` the one until it moves. In between, the tempo is a whole number of beats per minute.

## 2. Use note values
In a patch, write a note value in place of a time:

```toml
[inputs]
keys = "midi"

[outputs]
out = "midi"

[[flows]]
from = "keys"
to = "out"

[[flows]]
from = "keys"
through = [
  { node = "filter", type = "note" },
  { node = "delay", time = "1/8" },
  { node = "velocity", out = [0, 0.6] },
]
to = "out"
```

| Written | Note | In beats | At 120 bpm |
|---|---|---|---|
| `"1/1"` | whole note | 4 | 2 s |
| `"1/2"` | half note | 2 | 1 s |
| `"1/4"` | quarter note | 1 | 500 ms |
| `"1/8"` | eighth note | 1/2 | 250 ms |
| `"1/16"` | sixteenth note | 1/4 | 125 ms |
| `"1/8t"` | eighth note of a triplet: three in the time of two | 1/3 | 167 ms |
| `"1/8."` | dotted eighth note: half as long again | 3/4 | 375 ms |

A beat is always a quarter note, as in MIDI.

## 3. Choose the length with a knob
Make a list, and let a knob [declared as a selector](live-control.md) choose in it:

```toml
[params]
time = { type = "selector", options = ["1/16", "1/8t", "1/8", "1/8.", "1/4"], default = 2 }
```

The `step` of an [`arpeggiator`](../nodes/arpeggiator.md) is written in the same way. While the clock plays, its notes also fall exactly on the steps of the drum machine.

[`to_duration`](../nodes/to_duration.md) does not take note values: between an eighth note and a quarter note, nearly all the positions of the knob would be out of time.

## 4. Send the clock to other devices
```toml
[clock]
tempo = "120bpm"
to = ["drums", "synth"]     # names of outputs
play = "play_button"
```

These devices must be set to follow an external clock: the setting is often *Sync* or *Clock Source*, with *External*, *MIDI* or *USB*.

A MIDI clock has two parts:

- the **ticks**, 24 per beat, give the speed. MidiWeaver sends them all the time;
- **Start** and **Stop** say when to play. Most drum machines and sequencers wait for a Start before they play their pattern.

`play` is an `on_off` control, such as a button. Press it once for Start, and once more for Stop:

| Action | What the devices receive |
|---|---|
| MidiWeaver starts | the ticks |
| first press | Start: they begin their pattern together, on the next tick |
| second press | Stop: they stop, and the ticks go on |
| third press | Start: they begin again from the start of the pattern |

`play` is optional. Without it, start each device by hand.

The outputs in `to` receive this clock only. If a route brings the clock of a keyboard to one of them, it is dropped there: two clocks would give a speed that makes no sense.

**With `from`**, the clock of the device is passed on to these outputs, with its Start, Stop, Continue and position in the song. `play` is then an error, because this device decides.

When MidiWeaver stops, or when the device in `from` is unplugged, it sends Stop to the outputs if they were playing. A panic does not stop them.

## How the tempo of a device is measured
A MIDI clock does not say "120 bpm". It is a short message sent 24 times per beat, and the time between these ticks gives the tempo. They never arrive quite regularly, so MidiWeaver takes the average over the last beat:

- it begins after 7 ticks, about a quarter of a beat;
- a new tempo is fully reached after one beat;
- a tempo below 20 or above 300 bpm counts as 20 or 300.

**When the clock stops**, or its device is unplugged, the last tempo stays. The pause is not measured: when the clock comes back, the measure starts again.

**When the tempo changes**, the notes that wait in a `delay` keep their time. The next ones take the new tempo.

`midiweaver run <folder> --log-events` prints the tempo of the device when it is known, then each time it changes by 1 bpm or more. It does the same when a knob sets the tempo:

```text
    clock: 120 bpm
```

If nothing is printed, `midiweaver monitor` shows whether the device sends a clock.

## Good to know
- To an output that is not in `to`, the clock of a device goes along its routes, like its other messages. To stop it, see [`filter`](../nodes/filter.md).
- A device plugged in while the others play receives the ticks at once, but has missed the Start. Press `play` twice to start everything again.
- Each tick is planned from the one before, not from the moment it was sent. If one is late, the next ones are not.
