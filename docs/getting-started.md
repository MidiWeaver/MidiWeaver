# Getting started

**Not yet tried on a real Pi.**

You need a Raspberry Pi 3, 3+, 4 or 5 with Raspberry Pi OS 64-bit (Bookworm or later), a MIDI keyboard and a synthesizer, both on USB. Devices with only round DIN sockets need a USB-to-MIDI interface, or [sockets wired to the Pi](hardware/README.md). [Connect a MIDI device](guides/midi-devices.md) covers the other cases: Bluetooth, and no synthesizer at all.

## 1. Install
Download `midiweaver-arm64-deb` from the latest run of the [CI workflow](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/ci.yml?query=branch%3Amain) (GitHub login needed), unzip it, copy it to the Pi, then:

```sh
sudo apt install ./midiweaver_*_arm64.deb
```

## 2. Find your devices
Plug them in, then:

```sh
midiweaver ports
```

*Inputs* send MIDI to MidiWeaver, such as a keyboard. *Outputs* receive it, such as a synthesizer. If a device is missing, see [Solve a problem](guides/troubleshooting.md#a-device-is-missing).

To see what a keyboard or a controller sends, run `midiweaver monitor` and play. Stop it with Ctrl-C.

## 3. Copy an example

```sh
cp -r /usr/share/doc/midiweaver/examples/03-chord ~/first
```

The folder holds a complete configuration:

| File | Content |
|---|---|
| `hardware.toml` | your devices, each with a name you choose |
| `setup.toml` | what goes where |
| `patches/chord.toml` | the transformation: one key plays a chord |

In `~/first/hardware.toml`, set each `device` to a part of a name printed by `midiweaver ports`:

```toml
[inputs.keyboard]
type = "midi"
device = "KeyStep"

[outputs.synth]
type = "midi"
device = "USB MIDI"
```

## 4. Run it

```sh
midiweaver check ~/first
```

```sh
midiweaver run ~/first
```

Play a key: the synthesizer plays a major chord. Stop with Ctrl-C.

## 5. Change it
In `setup.toml`, give the patch another chord, here a minor one, then run it again:

```toml
[[routes]]
from = "keyboard"
use = "chord"
params = { intervals = [0, 3, 7] }
to = "synth"
```

## Next
- [The web page](guides/web.md) shows your setup in a browser. It also adds devices, knobs and buttons: move one, and it is found.
- To play without starting it by hand, [start it with the Pi](guides/start-with-the-pi.md).
- [Concepts](concepts.md) explains how these files fit together.
- The other examples, in `/usr/share/doc/midiweaver/examples`:

| Example | Shows |
|---|---|
| `00-passthrough` | the simplest route |
| `01-merge` | a keyboard and a controller on one channel |
| `02-gpio` | a potentiometer and a switch wired to the Pi |
| `03-chord` | one-finger chords |
| `04-controls` | the knobs and buttons of a MIDI controller |
| `05-live` | a knob that changes the chord |
| `06-scenes` | buttons that change the scene |
| `07-combine` | a pedal that takes a part of the volume set by a fader |
| `08-split` | a bass on the left hand |
| `09-buttons` | buttons that each choose a chord |
| `10-settings` | scenes that choose the sound of the synthesizer |
| `11-sounds` | buttons that each choose a bank and a program |
| `12-pickup` | a knob with two uses, without jumps |
| `13-encoders` | endless encoders, for a setting and for the scene |
| `14-wired-encoder` | an encoder and its button wired to the Pi |
| `15-midi-din` | the DIN sockets wired to the Pi |
| `16-dynamics` | a knob that sets two parameters through nodes |
| `17-echo` | an echo, and a knob for its time |
| `18-synced-echo` | an echo that follows the tempo of a drum machine |
| `19-clock` | a clock for a drum machine, with a knob for the tempo and a button to start |
| `20-arpeggiator` | arpeggios in time with a drum machine, with buttons for the order of the notes and to hold them |
| `21-rhythms` | a bass, chords and high notes from a single chord, each with its own rhythm |
| `22-envelope` | a filter that opens with each key, and a volume that pumps with the bass drum |
| `23-fading-arpeggio` | an arpeggio that fades away while you hold the chord |
| `24-lfo` | a filter that opens and closes in time with a drum machine, with a knob for the depth |
| `25-vibrato` | a vibrato that comes little by little on long notes |
| `26-moving-filter` | a knob, an envelope and an LFO that move the same filter together |
| `27-shared-arpeggio` | the same random arpeggio on two synthesizers, an octave apart |
| `28-force-and-sounds` | the filter follows the force of the notes, and one button goes through four sounds |
| `29-pedals` | the three pedals of a piano, wired to the Pi |
