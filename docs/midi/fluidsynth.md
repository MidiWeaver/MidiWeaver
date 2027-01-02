# Play sounds on the Pi with FluidSynth

**Not yet tried on a real Pi.**

[FluidSynth](https://www.fluidsynth.org) is a free synthesizer that runs on the Pi: with it, a keyboard and headphones are enough. It plays the 128 sounds of General MIDI, and drums on channel 10, from a file of recorded sounds, a *SoundFont*. For MidiWeaver, it is a synthesizer like any other.

These steps are for **Raspberry Pi OS Lite**. With the desktop version, see [the last section](#good-to-know).

## 1. Choose the sound output

| Output | Pi 3, 3+ and 4 | Pi 5 |
|---|---|---|
| a USB sound card or audio interface | yes: the best choice | yes |
| the 3.5 mm headphone socket | yes, with some noise | none |
| a sound card on top of the Pi (I2S) | yes, but it uses GPIO18 to 21: do not wire anything else there | the same |

Do not use a Bluetooth loudspeaker: the sound comes much too late to play. HDMI needs other settings, which are not covered here.

Plug it in, then find its name:

```sh
aplay -l
```

Each line begins like this one: the name is the word after `card 0:`, here `Headphones`.

```text
card 0: Headphones [bcm2835 Headphones], device 0: bcm2835 Headphones [bcm2835 Headphones]
```

## 2. Install it

```sh
sudo apt install --no-install-recommends fluidsynth alsa-utils
```

It comes with a small SoundFont of 6 MB. A better one takes 120 MB to download and about 150 MB of memory. Once installed, it is used in place of the small one:

```sh
sudo apt install fluid-soundfont-gm
```

## 3. Set it
The package also installs a service, which starts FluidSynth for your user. Write its settings in `~/.config/fluidsynth`, with the name of your output in place of `Headphones`:

```sh
mkdir -p ~/.config
nano ~/.config/fluidsynth
```

```text
OTHER_OPTS='-p FluidSynth -a alsa -m alsa_seq -o audio.alsa.device=plughw:CARD=Headphones -r 48000 -z 128 -c 3 -g 0.5'
```

| Option | Meaning |
|---|---|
| `-p FluidSynth` | the name of its MIDI port. **Keep it:** without it, the name holds a number that changes at each start, and MidiWeaver could lose it |
| `-a`, `-o audio.alsa.device` | the sound output |
| `-m alsa_seq` | how it receives MIDI |
| `-r`, `-z`, `-c` | the sound, in pieces: see [Delay and crackling](#delay-and-crackling) |
| `-g` | the volume: 0.2 if it is left out. Too high, chords are distorted |

To use another SoundFont, add a line `SOUND_FONT=/home/pi/sounds/mine.sf2`, with the whole path.

## 4. Start it
The first line also starts it with the Pi, before anyone logs in:

```sh
sudo loginctl enable-linger $USER
systemctl --user restart fluidsynth
```

Turn the volume down, then check that it is there and play one note:

```sh
midiweaver ports
midiweaver send FluidSynth note 1 60 100
```

*Outputs* must list `FluidSynth:FluidSynth`, and the note must be heard.

## 5. Use it in MidiWeaver
In `hardware.toml`:

```toml
[outputs.synth]
type = "midi"
device = "FluidSynth"
```

Every example works with it: start with `00-passthrough`. Choose the sounds in `setup.toml`, here strings on channel 1:

```toml
[[send]]
to = "synth"
channel = 1
program = 48
```

Programs count from 0, and many lists from 1: take 1 off. [Scenes](../guides/scenes.md#prepare-the-synthesizer) can each have their own. Without any choice, every channel plays a piano, except channel 10.

MidiWeaver and FluidSynth can start in any order: MidiWeaver connects it when it appears, and sends it these settings.

## Delay and crackling
FluidSynth prepares the sound in `-c` pieces of `-z` samples. With `-r 48000 -z 128 -c 3`, the delay is 3 × 128 / 48000, or 8 ms.

- **It crackles:** raise `-z` to 256, then to 512. If it only crackles with many notes, limit them: add `-o synth.polyphony=64`.
- **Notes come late:** lower `-z` to 64.

After each change, run `systemctl --user restart fluidsynth`. The sound output can refuse a value and take another one: `journalctl --user -u fluidsynth` says so.

## It stays silent
- **`midiweaver ports` does not list it:** see why with `systemctl --user status fluidsynth`.
- **It is listed, but nothing is heard:** try the output alone, with FluidSynth stopped:

  ```sh
  systemctl --user stop fluidsynth
  speaker-test -D plughw:CARD=Headphones -c 2 -t wav -l 1
  ```

  If nothing is heard either, raise the volume with `alsamixer` (F6 chooses the card), and check the name of step 1. Then start FluidSynth again.
- **`Device or resource busy`:** another program uses the output, often a second FluidSynth that you started yourself. `pgrep -a fluidsynth` must print one line.

## Good to know
- **CC 74 and 71 have no effect** with most SoundFonts: the examples that move a filter seem to do nothing. The volume (CC 7 and 11), the pan (10), the modulation (1), the sustain pedal (64), the reverb (91) and the chorus (93) work.
- **It uses the processor** as much as it plays notes. On Pi 3 and 3+, look at *CPU* in the [web page](../guides/web.md#at-the-top), and [measure the latency](../reference/commands.md#latency) of MidiWeaver while it plays.
- **Its service opens the network port 9800, without a password.** On a network that you share, somebody could change its sounds or stop it. MidiWeaver does not use this port.
- **With the desktop version** of Raspberry Pi OS, another program already holds the sound output. Replace `-a alsa` by `-a pulseaudio` and remove `-o audio.alsa.device=…`: the sound goes where the desktop sends it, a little later.
- **To remove it from startup:** `systemctl --user disable --now fluidsynth`. If it still starts, `systemctl --user mask fluidsynth`.
