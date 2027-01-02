# Solve a problem

Start with these two commands:

```sh
midiweaver check <folder>
```

```sh
midiweaver run <folder> --log-events
```

The first explains mistakes, with the file and the line. The second prints what is received and every MIDI message sent. [`midiweaver monitor`](../reference/commands.md#monitor) shows what your devices send, without any configuration.

The [log of the web page](web.md#log-what-comes-in-and-what-goes-out) shows the same while you play, without stopping anything: what goes out is under what caused it.

If MidiWeaver [starts with the Pi](start-with-the-pi.md), read its messages with `journalctl -u midiweaver@$USER`, and stop it before running it yourself.

## Every note is sent twice
Two MidiWeavers are running, probably the service and a `midiweaver run` in a terminal. `pgrep -a midiweaver` lists them. [Stop one of them](start-with-the-pi.md#every-day).

## A device is missing
- `lsusb` does not show it: try another cable (some USB cables only charge) and another port.
- `midiweaver ports` cannot access MIDI: add your user to the `audio` group with `sudo usermod -aG audio $USER`, then log in again.
- `run` says that it is waiting for it: compare `device` with the names printed by `midiweaver ports`. It is connected as soon as it appears.
- `run` says that several ports match: write a longer part of the name, or [add a `usb_` key](../hardware/usb-midi.md#devices-with-the-same-name).

For another kind of connection, see [Bluetooth](../hardware/bluetooth-midi.md#it-does-not-appear), [FluidSynth](fluidsynth.md#it-stays-silent), and below for the DIN sockets.

## A DIN output is silent
`run --log-events` prints `out` lines, but the device receives nothing:

- Send it a single note: `midiweaver send ttyAMA0 note 1 60 100`, once `run` is stopped.
- Check the wiring of the [socket](../hardware/midi-din-out.md#wiring), pins 4 and 5 first: they are easily swapped.
- The cable must go to the MIDI **IN** of the device.
- Run `cat /proc/cmdline`: it must not contain `console=ttyAMA0`. Otherwise, the Pi sends its own text to the socket: [turn the login shell off](../hardware/midi-din-out.md#enable-the-serial-port).
- On Pi 3, 3+ and 4, run `ls -l /dev/serial0`: it must lead to `ttyAMA0`. Otherwise, `disable-bt` is missing.

`run` says that `/dev/ttyAMA0` does not exist, or cannot be used: go through [the same steps](../hardware/midi-din-out.md#enable-the-serial-port) again.

## A DIN input receives nothing
Stop `run`, then use `midiweaver monitor <folder>` and play:

- The cable must come from the MIDI **OUT** of the device, not from its THRU.
- Check the [wiring](../hardware/midi-din-in.md#wiring): pins 4 and 5 of the socket, the direction of the diode, and the 470 Ω resistor between pin 4 of the optocoupler and 3.3 V.
- Go through [the settings of the serial port](../hardware/midi-din-out.md#enable-the-serial-port) again.
- If you have both sockets, [connect one to the other](../hardware/midi-din-in.md#check) to know whether the device or the Pi is at fault.

## Which CC does my knob send?
In the [web page](web.md#devices-add-a-knob-a-pedal-a-synthesizer), *Add a knob or a button* finds it when you move the knob, and writes it in the file.

Without the page, start this, then turn the knob or hit the pad:

```sh
midiweaver monitor
```

It shows the channel and the CC number, or the note of a pad, and [the line that names it](../reference/commands.md#monitor) in `hardware.toml`.

Other programs, such as `aseqdump`, may count channels from 0. MidiWeaver counts them from 1.

## "expects unipolar, but `...` is on_off"
Each CC has a [default type](../reference/midi-messages.md#control-changes), which follows its MIDI meaning. If your controller uses the number for something else, add `as` to the input in `hardware.toml`, for example `as = "unipolar"`.

## A note keeps sounding
Send a panic from another terminal, or with the [panic switch](../reference/hardware-toml.md#panic):

```sh
midiweaver panic
```

It covers the channels used since MidiWeaver started. After a crash, it cannot stop older notes: use the panic of the synthesizer.

Then please [report it](https://github.com/MidiWeaver/MidiWeaver/issues) with your TOML files and the model of the synthesizer: this should not happen.

## A knob does nothing
With `pickup = true`, it may be [waiting to reach the value in use](pickup.md#a-knob-does-nothing). Turn it from one end to the other.

## A potentiometer or a switch misbehaves
- Values change by themselves, or a switch gives several notes: see the page of the [MCP3008](../hardware/mcp3008.md#check) or of the [MCP23017](../hardware/mcp23017.md#check).
- An encoder goes the wrong way, or gives too many or too few clicks: see [its page](../hardware/encoders.md#check).
- `cannot use GPIO…`: another MidiWeaver is running, or something else uses this pin.
- The device is not found: check that SPI or I2C is enabled, as explained on the same pages.
