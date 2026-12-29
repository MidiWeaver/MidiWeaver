# Send to Ableton Live

**Not yet tried on a real Pi.**

The Pi appears in Live as a MIDI controller: you can play instruments, record, and turn Live's knobs.

## 1. Connect the Pi to the computer
The computer needs a MIDI IN: the DIN socket of an audio interface, or a USB-to-MIDI cable.

| On the Pi | Cable |
|---|---|
| a [DIN socket](../hardware/midi-din-out.md) wired to it | MIDI cable to the MIDI IN of the computer |
| a [USB-to-MIDI interface](../hardware/usb-midi.md) | MIDI cable from its OUT to the MIDI IN of the computer |

With a USB-to-MIDI cable on the computer, plug the end marked *IN* into the socket of the Pi. If nothing arrives, try the other end: brands do not agree on these names.

A USB cable directly between the Pi and the computer is not supported.

Plug your keyboards and controllers into the Pi, not into the computer.

## 2. Send to it
Take any [example](../getting-started.md#3-copy-an-example). In `hardware.toml`, replace the output and keep its name, so that nothing else changes:

```toml
[outputs.synth]
type = "midi_din"
```

With a USB-to-MIDI interface on the Pi, use `type = "midi"` and its `device` instead. Then:

```sh
midiweaver run ~/first --log-events
```

## 3. Set up Live
1. Open the settings (*Preferences* in older versions), *Link, Tempo & MIDI*.
2. In *MIDI Ports*, find the **input** of your interface. Turn on *Track*, to play and record, and *Remote*, to control Live's knobs.
3. On a MIDI track with an instrument, set *MIDI From* to your interface, then arm the track.
4. Play a note on the keyboard plugged into the Pi.

To control a knob of Live with a CC: click *MIDI*, at the top right, click the knob, move your control, then click *MIDI* again.

## 4. Things to try

| Example | In Live |
|---|---|
| `00-passthrough` | the instrument plays as if the keyboard were plugged into the computer |
| `02-gpio` | map CC 91 of the potentiometer to a knob; the switch plays a note |
| `03-chord` | record one key: the clip holds the three notes of the chord |
| `05-live` | record while turning the knob: the kind of chord changes |
| `07-combine` | map CC 7 to the volume of a track: the fader and the pedal both act on it |
| `08-split` | record channel 1 and channel 2 on two tracks: one for each hand |

The channel can be chosen under *MIDI From*: if your patches send on several channels, give each its own track.

## Nothing arrives
- `out` lines are printed: see [A DIN output is silent](troubleshooting.md#a-din-output-is-silent).
- No `out` line: the problem is before the output. See [Solve a problem](troubleshooting.md).
