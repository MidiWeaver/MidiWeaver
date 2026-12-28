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

## If a device is missing
- `lsusb` does not show it: try another cable (some USB cables only charge) and another port.
- `midiweaver ports` cannot access MIDI: add your user to the `audio` group with `sudo usermod -aG audio $USER`, then log in again.

## Devices
None has been tested yet.

- **Devices with only 5-pin MIDI DIN sockets** (check the back panel of older instruments, such as a Yamaha P-120) need a USB-to-MIDI interface. Direct DIN wiring comes after v0.
- **Bluetooth** is not supported in v0: use the USB cable.
- **MPE** (Roli Block and others) is not handled in v0: each message is treated as ordinary MIDI.
