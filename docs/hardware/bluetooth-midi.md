# Bluetooth MIDI devices

**Not yet tried on a real Pi.**

Keyboards and controllers that send MIDI over Bluetooth, and the synthesizers that receive it. MidiWeaver needs nothing special: the Bluetooth service of Linux, BlueZ, shows each one as a MIDI port, like a USB device.

If the device also has a USB port, [use the cable](usb-midi.md) on stage: it is faster, and nothing disturbs it.

## Parts
- The device, charged. It must be made for **MIDI over Bluetooth** (also called BLE-MIDI): a keyboard to write text, or a loudspeaker, is something else.
- A Raspberry Pi 3, 3+, 4 or 5: all have Bluetooth. Nothing has to be installed: Raspberry Pi OS comes with BlueZ and its MIDI part.

## With DIN sockets
On Pi 3, 3+ and 4, the [DIN sockets](midi-din-out.md#enable-the-serial-port) take the serial port that Bluetooth uses, and their guide turns Bluetooth off with `dtoverlay=disable-bt`. The Pi 5 has both. On the others, choose:

| Use | How |
|---|---|
| a USB-to-MIDI interface, in place of the sockets | the simplest: remove `dtoverlay=disable-bt` from `/boot/firmware/config.txt` and restart |
| a USB Bluetooth adapter | keep `disable-bt`, which only turns off the one of the Pi. The adapter must work with Linux |
| the other serial port for Bluetooth | replace `dtoverlay=disable-bt` by the two lines `dtoverlay=miniuart-bt` and `core_freq=250`, and restart. Raspberry Pi [documents it](https://www.raspberrypi.com/documentation/computers/configuration.html), but it slows down Bluetooth and a part of the Pi: [measure the latency](../reference/commands.md#latency) again |

## Connect
1. Check that Bluetooth is on:

   ```sh
   bluetoothctl show
   ```

   It must print `Powered: yes`. Otherwise, see [It does not appear](#it-does-not-appear).
2. Prepare the device: unplug its USB cable, and turn Bluetooth off on the phone or the computer that it knows, because it only talks to one at a time. Then put it in pairing mode, as its manual says.
3. Start `bluetoothctl`, and look for it:

   ```sh
   bluetoothctl
   ```

   ```text
   scan le
   ```

   After a few seconds, a line gives its address and its name (made up here):

   ```text
   [NEW] Device AA:BB:CC:DD:EE:FF Seaboard
   ```
4. Still in `bluetoothctl`, with the address of your device, one line after the other. Answer `yes` if it asks something:

   ```text
   pair AA:BB:CC:DD:EE:FF
   trust AA:BB:CC:DD:EE:FF
   connect AA:BB:CC:DD:EE:FF
   scan off
   quit
   ```

   `trust` lets it come back by itself: the next time, turning it on should be enough.

## Configuration

```toml
[inputs.keyboard]
type = "midi"
device = "Seaboard"
```

`device` is a part of the name that `midiweaver ports` prints, here `Seaboard:Seaboard Bluetooth`. An output is written in the same way, under `[outputs.synth]`. Its knobs are named [like those of a USB device](usb-midi.md#configuration). The `usb_` keys do not apply: two devices with the same name cannot be told apart.

If the device is sometimes used with its cable, its USB name may also hold this word. Write `device = "Seaboard Bluetooth"` to take only this connection.

## Check

```sh
midiweaver ports      # it is listed
midiweaver monitor    # play: its notes are printed
```

Then turn the device off while a key is held: the note must stop. Turn it on: it must be connected again, and play.

## It does not appear
- **`No default controller available`:** Bluetooth is turned off for the DIN sockets: see [With DIN sockets](#with-din-sockets). Otherwise, `systemctl status bluetooth` must say `active`.
- **`Powered: no`:** run `sudo rfkill unblock bluetooth`, then `bluetoothctl power on`.
- **`scan le` does not show it:** it is no longer in pairing mode, or a phone or a computer has taken it. Put it next to the Pi.
- **It is paired, but `midiweaver ports` does not list it:** run `bluetoothctl info <address>`. It must print `Connected: yes`, and a line with `03b80e5a-ede8-4b33-a751-6ce34ec4c700`, which means MIDI.
- **It connects, then leaves at once:** `bluetoothctl remove <address>`, forget the Pi in the settings of the device if it has any, and pair it again.
- **It does not come back after a restart:** `bluetoothctl connect <address>`. If this is needed every time, `trust` is missing.

## A note comes late
Linux exchanges messages with the device every 30 to 50 ms, unless the device asks for less. To ask for less yourself, add these two lines under `[LE]` in `/etc/bluetooth/main.conf`:

```text
MinConnectionInterval=6
MaxConnectionInterval=12
```

They count in steps of 1.25 ms: 7.5 to 15 ms. Then run `sudo systemctl restart bluetooth`, and turn the device off and on.

If notes come in bursts, move the Pi closer, take it out of a metal box, and use a network cable or Wi-Fi at 5 GHz.

## Good to know
- The delay cannot be measured with `midiweaver latency`, and changes from one note to the next. Compare by ear with the USB cable.
- When the device goes too far or its battery is empty, its notes, its sustain pedal, its pitch bend and its aftertouch are released, as with a cable that is unplugged.
- **Avoid a [clock](../guides/tempo.md) over Bluetooth:** the delay that varies makes the tempo unsteady.
- **MPE** (Seaboard and others) is [not handled yet](../guides/midi-devices.md#not-supported).
