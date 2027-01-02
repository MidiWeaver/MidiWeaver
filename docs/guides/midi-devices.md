# Connect a MIDI device

**Not yet tried on a real Pi.**

Every kind of connection is set up in the same way: make the device visible to the Pi, give it a name in `hardware.toml`, then use this name. This page helps you choose one, and says which ones do not go together.

## Which connection?

| Your device has | Use | Needs |
|---|---|---|
| a USB port | [USB](../hardware/usb-midi.md): the simplest, and the safest on stage | a cable |
| round 5-pin sockets | a USB-to-MIDI interface, set up like any [USB device](../hardware/usb-midi.md) | the interface |
| | or sockets wired to the Pi, to [send](../hardware/midi-din-out.md) and to [receive](../hardware/midi-din-in.md) | soldering, a serial port to turn on |
| 3.5 mm jack sockets marked MIDI | the same as round sockets, with the adapter of the device. There are two kinds, A and B: the wrong one stays silent | the adapter |
| only Bluetooth | [Bluetooth](../hardware/bluetooth-midi.md) | pairing it once |
| nothing: you have no synthesizer | [FluidSynth](fluidsynth.md), a synthesizer that runs on the Pi | a program to install, a sound output |

If a device has several, take the first of this table.

| | Sends and receives | Delay | When it goes away |
|---|---|---|---|
| USB | both | very little | its notes are released, and it is connected again when it is back |
| DIN sockets | one socket each | about 1 ms per note or CC | only seen with [some devices](../hardware/midi-din-in.md#good-to-know) |
| Bluetooth | both | varies, and is [often the longest](../hardware/bluetooth-midi.md#a-note-comes-late) | as with USB |
| FluidSynth | receives | that of [the sound output](fluidsynth.md#delay-and-crackling) | as with USB |

## What does not go together

| | Pi 3, 3+ and 4 | Pi 5 |
|---|---|---|
| DIN sockets and the Bluetooth of the Pi | **one or the other**, unless you [do this](../hardware/bluetooth-midi.md#with-din-sockets) | both |
| DIN sockets and a login shell on the serial port | no | no |
| FluidSynth and the headphone socket of the Pi | yes | no such socket: use [another output](fluidsynth.md#1-choose-the-sound-output) |
| a sound card on top of the Pi (I2S) and something wired to GPIO18, 19, 20 or 21 | no | no |
| Bluetooth and Wi-Fi at 2.4 GHz | yes, but they share the same radio: prefer a network cable, or Wi-Fi at 5 GHz, which the Pi 3 does not have | the same |

Everything else can be used at once: several USB devices, Bluetooth and FluidSynth, for example. Several devices can play one synthesizer, and one keyboard can play several.

## Step by step
1. **Check your user.** `groups` must print `audio`, and `dialout` for the DIN sockets. Add a missing one with `sudo usermod -aG audio $USER`, then log in again.
2. **Connect the device**, as its page says: [USB](../hardware/usb-midi.md#connect), [DIN output](../hardware/midi-din-out.md#wiring), [DIN input](../hardware/midi-din-in.md#wiring), [Bluetooth](../hardware/bluetooth-midi.md#connect), [FluidSynth](fluidsynth.md).
3. **See it.** It must be in the list of:

   ```sh
   midiweaver ports
   ```

   The DIN sockets are never listed: go on without it.
4. **Listen to it**, if it sends. Play, and turn its knobs:

   ```sh
   midiweaver monitor
   ```

   For a DIN input, give the folder of the configuration, once step 5 is done: `midiweaver monitor <folder>`.
5. **Give it a name.** The page [*Devices*](web.md#devices-add-a-knob-a-pedal-a-synthesizer) does it for you. By hand, in `hardware.toml`:

   ```toml
   [inputs.keyboard]
   type = "midi"
   device = "KeyStep"

   [outputs.synth]
   type = "midi"
   device = "FluidSynth"
   ```

   `device` is a part of the name that `midiweaver ports` prints. A DIN socket has `type = "midi_din"` and no `device`. A device that sends and receives needs both an input and an output.
6. **Use it** in a [route](../reference/setup-toml.md), then play:

   ```sh
   midiweaver run <folder> --log-events
   ```

   Each message that comes in and goes out is printed. The [log of the web page](web.md#log-what-comes-in-and-what-goes-out) shows the same.
7. **Once it works**, [start it with the Pi](start-with-the-pi.md). Restart the Pi once, to check that everything comes back without you.

If something is missing, see [Solve a problem](troubleshooting.md#a-device-is-missing).

## Not supported
- **A USB cable between the Pi and a computer**: use DIN sockets or an interface, as in [Send to Ableton Live](ableton-live.md#1-connect-the-pi-to-the-computer).
- **MIDI over the network.**
- **MPE**, where each note has its own channel, as on a Seaboard: every message passes as ordinary MIDI. Unchanged, to a synthesizer that knows MPE, it should play normally. A patch that changes or merges the channels mixes the notes up.
