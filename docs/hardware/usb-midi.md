# USB MIDI devices

**Not yet tried on a real Pi.**

Keyboards, controllers and synthesizers with a USB port. Class-compliant devices, which are the most common, need no driver.

## Parts
- A USB data cable (some cables only charge).
- The official power supply for your Pi, which also powers the devices.
- With several devices, or if the Pi reports low voltage, a powered USB hub.

A device with only round 5-pin DIN sockets, such as many older instruments, needs a USB-to-MIDI interface. You can also wire sockets to the Pi, to [send](midi-din-out.md) and to [receive](midi-din-in.md).

## Connect
Plug the device into any USB-A port of the Pi 3, 3+, 4 or 5. On Pi 4 and 5, the USB 2 (black) and USB 3 (blue) ports both work. The power connector of the Pi is not a port for MIDI devices.

## Configuration
The [web page](../guides/web.md#devices-add-a-knob-a-pedal-a-synthesizer) shows the devices plugged in, and writes this for you. By hand:

```toml
[inputs.keyboard]
type = "midi"
device = "KeyStep"

[outputs.synth]
type = "midi"
device = "USB MIDI"
```

`device` is a part of a name printed by `midiweaver ports`, in any case. A whole name wins over a part. If several ports still match, MidiWeaver lists them: write a longer part, or see below.

To use one knob, fader or button of a device as a control, name its CC:

```toml
[inputs.cutoff]
type = "cc"
source = "keyboard"
channel = 1
cc = 74
```

Its number gives it a [default type](../reference/midi-messages.md#control-changes); if it does not suit your knob, add `as`. To find the number, see [Which CC does my knob send?](../guides/troubleshooting.md#which-cc-does-my-knob-send) The pitch wheel, the aftertouch and program changes can be controls too. All the keys are in [hardware.toml](../reference/hardware-toml.md).

### Devices with the same name
Under each port of a USB device, `midiweaver ports` prints lines such as these (values made up):

```toml
usb_id = "1234:5678"      # the model
usb_serial = "ABC123"     # this unit, if the device has a serial number
usb_path = "1-1.3"        # the socket it is plugged in
```

Copy one or more of them next to `device`. Every key given must match. `usb_serial` follows the device to any socket. `usb_path` follows the socket: it is the way to tell apart two identical devices without a serial number, but it changes if you move the cable and differs between Pi models.

## Check

```sh
lsusb                 # the device is seen on USB
amidi -l              # it offers MIDI ports (package alsa-utils)
midiweaver ports      # the names MidiWeaver sees
vcgencmd get_throttled   # 0x0: no power problem so far
```

If the device is missing, see [Solve a problem](../guides/troubleshooting.md#a-device-is-missing).

## Good to know
- A device can be plugged in or unplugged at any time. When it is unplugged, its notes, its sustain pedal, its pitch bend and its aftertouch are released.
- A device that also has [Bluetooth](bluetooth-midi.md) can be used without its cable, with more delay.
- **MPE** (Roli Block and others) is not handled yet: each message is treated as ordinary MIDI.
