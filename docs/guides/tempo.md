# Follow a tempo

An echo sounds better when it falls on the beat. For this, MidiWeaver needs a tempo, and durations written as note values. The example `18-synced-echo` does both.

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

[`to_duration`](../nodes/to_duration.md) does not take note values: between an eighth note and a quarter note, nearly all the positions of the knob would be out of time.

## How the tempo of a device is measured
A MIDI clock does not say "120 bpm". It is a short message sent 24 times per beat, and the time between these ticks gives the tempo. They never arrive quite regularly, so MidiWeaver takes the average over the last beat:

- it begins after 7 ticks, about a quarter of a beat;
- a new tempo is fully reached after one beat;
- a tempo below 20 or above 300 bpm counts as 20 or 300.

**When the clock stops**, or its device is unplugged, the last tempo stays. The pause is not measured: when the clock comes back, the measure starts again.

**When the tempo changes**, the notes that wait in a `delay` keep their time. The next ones take the new tempo.

`midiweaver run <folder> --log-events` prints the tempo when it is known, then each time it changes by 1 bpm or more:

```text
    clock: 120 bpm
```

If nothing is printed, `midiweaver monitor` shows whether the device sends a clock.

## Good to know
- The clock also goes along the routes of its device, like its other messages. To stop it, see [`filter`](../nodes/filter.md).
- MidiWeaver does not send a clock of its own yet.
