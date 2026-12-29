# Solve a problem

Start with these two commands:

```sh
midiweaver check <folder>
```

```sh
midiweaver run <folder> --log-events
```

The first explains mistakes, with the file and the line. The second prints every MIDI message received and sent.

## A device is missing
- `lsusb` does not show it: try another cable (some USB cables only charge) and another port.
- `midiweaver ports` cannot access MIDI: add your user to the `audio` group with `sudo usermod -aG audio $USER`, then log in again.
- `run` says that it is waiting for it: compare `device` with the names printed by `midiweaver ports`. It is connected as soon as it appears.
- `run` says that several ports match: write a longer part of the name, or [add a `usb_` key](../hardware/usb-midi.md#devices-with-the-same-name).

## Which CC does my knob send?
Take the name of the device from `aconnect -l`, then turn the knob:

```sh
aseqdump -p "name of the device"
```

It shows the channel and the CC number. **It counts channels from 0, MidiWeaver from 1.**

## "expects unipolar, but `...` is on_off"
Each CC has a [default type](../reference/midi-messages.md#control-changes), which follows its MIDI meaning. If your controller uses the number for something else, add `as` to the input in `hardware.toml`, for example `as = "unipolar"`.

## A note keeps sounding
Send a panic from another terminal, or with the [panic switch](../reference/hardware-toml.md#panic):

```sh
pkill -USR1 midiweaver
```

It covers the channels used since MidiWeaver started. After a crash, it cannot stop older notes: use the panic of the synthesizer.

Then please [report it](https://github.com/MidiWeaver/MidiWeaver/issues) with your TOML files and the model of the synthesizer: this should not happen.

## A potentiometer or a switch misbehaves
- Values change by themselves, or a switch gives several notes: see the page of the [MCP3008](../hardware/mcp3008.md#check) or of the [MCP23017](../hardware/mcp23017.md#check).
- The device is not found: check that SPI or I2C is enabled, as explained on the same pages.
