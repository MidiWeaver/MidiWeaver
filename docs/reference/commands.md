# Commands

| Command | Does |
|---|---|
| `midiweaver ports` | lists the MIDI devices, with the keys that identify them |
| `midiweaver check <folder>` | checks a configuration without running it |
| `midiweaver run <folder>` | runs a configuration until Ctrl-C |
| `midiweaver latency <send to> <receive from>` | measures the time a message takes |

A folder holds [`hardware.toml`](hardware-toml.md), [`setup.toml`](setup-toml.md) and, if needed, a `patches` folder.

## ports
*Inputs* are devices that send MIDI, *outputs* those that receive it. A device can be in both lists and have several ports. `Midi Through` is a virtual port of Linux. A [DIN output](../hardware/midi-din-out.md) is not listed. The `usb_` lines are explained in [Devices with the same name](../hardware/usb-midi.md#devices-with-the-same-name).

## check
Prints each problem with its file, line and reason:

```text
setup.toml:3: input `knob` of patch `chord-bass` expects unipolar, but `controller` is midi
```

A line that starts with `warning:` is a probable mistake that does not prevent running.

## run
- It refuses to start if the configuration has errors.
- A device that is missing is connected when you plug it in. When one is unplugged, its notes, its sustain pedal, its pitch bend and its aftertouch are released.
- `--log-events`, after the folder, prints every MIDI message received and sent. Leave it out when measuring latency.
- **Panic**, which releases every note: `pkill -USR1 midiweaver` from another terminal.
- Ctrl-C releases the notes, then stops.

## latency
Sends 1000 messages to one port and times their return on another. [Trying MidiWeaver on a Pi](../pi-test.md#4-latency) explains how to use it.
