# USB MIDI devices on a Raspberry Pi (not yet tested)

Applies to Raspberry Pi 3, 3+, 4 and 5 running Raspberry Pi OS 64-bit (Bookworm or later). No driver is needed for class-compliant USB MIDI devices.

## Connect
- Plug the device into any USB-A port of the Pi. On Pi 4 and 5, the USB 2 (black) and USB 3 (blue) ports both work.
- The Pi powers the device. Use the official power supply for your model. With several devices, or if the Pi reports low voltage, use a powered USB hub. Check with `vcgencmd get_throttled`: `throttled=0x0` means no problem so far.
- The power connector of the Pi is not a port for MIDI devices.

## Check
```sh
lsusb                 # the device is seen on USB
amidi -l              # it offers MIDI ports (package alsa-utils)
midiweaver ports      # the names MidiWeaver sees
```

`midiweaver ports` lists *inputs* (devices that send MIDI to the engine, such as keyboards and controllers) and *outputs* (devices it can send MIDI to, such as synthesizers). A device can be in both lists, and can have several ports. `Midi Through` is a virtual port of Linux.

To see what a device sends, use its name from `aconnect -l`:

```sh
aseqdump -p "name of the device"
```

## Run
Create a folder with `hardware.toml`, `setup.toml` and, if needed, a `patches` folder ([patches.md](patches.md)), for instance from an example:

```sh
cp -r /usr/share/doc/midiweaver/examples/01-merge ~/merge
```

In `~/merge/hardware.toml`, set each `device` to a part of a name printed by `midiweaver ports`, for instance `device = "nanoKONTROL"`. Case is ignored. A whole name wins over a part; if several ports still match, the engine lists them and you must write a longer part. Then:

```sh
midiweaver check ~/merge
midiweaver run ~/merge --log-events
```

- A device that is missing is connected when you plug it in. When one is unplugged, its notes are released.
- Panic (release everything): `pkill -USR1 midiweaver` from another terminal. It covers the channels used since the engine started: after a crash, it cannot stop older notes, so use the panic of the synth.
- Stop with Ctrl-C: the notes are released first.
- `--log-events` prints every message received and sent. Leave it out when measuring latency.
- Potentiometers and switches: see [hardware.md](hardware.md).

## Use a knob or a button
A knob, fader or button that sends a CC can be named in `hardware.toml` and used like a wired one. `aseqdump` shows its channel and number; it counts channels from 0, MidiWeaver from 1. Its number gives it a default type ([midi-messages.md](midi-messages.md#control-changes)); if it does not suit your knob or button, add `as`. The example `04-controls` shows a knob, a button and a program selector; [patches.md](patches.md#using-a-cc-as-a-control) explains the choices.

## Devices with the same name
Under each port of a USB device, `midiweaver ports` prints lines such as these (values made up):

```toml
usb_id = "1234:5678"      # the model
usb_serial = "ABC123"     # this unit, if the device has a serial number
usb_path = "1-1.3"        # the socket it is plugged in
```

Copy one or more of them next to `device` in `hardware.toml`. Every key given must match. `usb_serial` follows the device to any socket. `usb_path` follows the socket: it is the way to tell apart two identical devices without a serial number, but it changes if you move the cable and differs between Pi models.

## If a device is missing
- `lsusb` does not show it: try another cable (some USB cables only charge) and another port.
- `midiweaver ports` cannot access MIDI: add your user to the `audio` group with `sudo usermod -aG audio $USER`, then log in again.

## Devices
None has been tested yet.

- **Devices with only 5-pin MIDI DIN sockets** (check the back panel of older instruments, such as a Yamaha P-120) need a USB-to-MIDI interface. Direct DIN wiring comes after v0.
- **Bluetooth** is not supported in v0: use the USB cable.
- **MPE** (Roli Block and others) is not handled in v0: each message is treated as ordinary MIDI.
