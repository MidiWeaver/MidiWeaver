# MIDI DIN output

**Not yet tried on a real Pi.**

A round 5-pin MIDI OUT socket wired to the Pi. It sends to a synthesizer, a drum machine, or a [computer running Ableton Live](../guides/ableton-live.md). To receive, see [MIDI DIN input](din-in.md).

## Parts
- 1 female DIN socket, 5 pins at 180° (sold for MIDI)
- 1 resistor, 33 Ω, 0.5 W ([orange, orange, black, gold](../hardware/README.md#resistor-colours))
- 1 resistor, 10 Ω, 0.25 W ([brown, black, black, gold](../hardware/README.md#resistor-colours))

These are the values of the MIDI specification for 3.3 V. Most drawings on the web are for 5 V, with two resistors of 220 Ω: they do not suit the Pi.

## Wiring
Read [Before wiring](../hardware/README.md#before-wiring) first. Schematic: [PDF](../../hardware/midi-din-out/midi-din-out.pdf). On a [breadboard](../hardware/README.md#breadboard-layouts):

![MIDI DIN output on a breadboard](../../hardware/midi-din-out/midi-din-out-breadboard.svg)

| DIN socket | Through | Pi 3, 3+, 4 and 5 |
|---|---|---|
| 4 | 33 Ω | 3.3 V (1) |
| 5 | 10 Ω | GPIO14, TXD (8) |
| 2 | – | GND (6) |
| 1 and 3 | – | not connected |

- **The pins of the socket are not in order.** Seen from the back, where the wires are soldered, with the notch at the top, they go 1, 4, 2, 5, 3 from left to right. From the front, it is the mirror image: 3, 5, 2, 4, 1. The numbers are usually moulded next to them: trust those.
- If pins 1 and 6 of the Pi are taken by another component, use 3.3 V (17) and GND (14): they are the same supply.
- Nothing protects GPIO14: a short circuit between pins 4 and 5 of the socket can damage it. Check with a multimeter before powering on.

When everything is wired, [check it and power the Pi on](../hardware/README.md#power-on): it supplies the circuit.

## Enable the serial port
1. `sudo raspi-config`, *Interface Options*, *Serial Port*: answer **No** to the login shell and **Yes** to the serial port hardware. Do not reboot yet.
2. Add these lines at the end of `/boot/firmware/config.txt`, unless they are already there:

   | Model | Lines |
   |---|---|
   | Pi 3, 3+ and 4 | `enable_uart=1` and `dtoverlay=disable-bt` |
   | Pi 5 | `dtparam=uart0=on` |

3. Reboot.
4. Check that `/dev/ttyAMA0` exists and that your user is in the `dialout` group (`groups`). If it is not, run `sudo usermod -aG dialout $USER` and log in again.

On Pi 3, 3+ and 4, `disable-bt` turns Bluetooth off, because it uses the serial port that suits MIDI. To have both, see [With DIN sockets](bluetooth.md#with-din-sockets). The Pi 5 keeps Bluetooth.

Do not add the `midi-uart0` overlay that some guides mention: MidiWeaver sets the speed of MIDI itself, and both together give a wrong speed.

## Configuration

```toml
[outputs.synth]
type = "midi_din"
```

| Key | Purpose |
|---|---|
| `port` | another serial port, such as `"ttyAMA2"`; `"ttyAMA0"` by default |

## Check
1. Connect the socket to the MIDI IN of a synthesizer.
2. Copy the example `00-passthrough`. In `hardware.toml`, replace the output by the one above, and set `device` of the keyboard.
3. Run `midiweaver run <folder> --log-events`. It must print ``output synth: connected to `/dev/ttyAMA0` ``.
4. Play: each `out synth` line must be heard.

Without a keyboard, stop `run` and use `midiweaver send ttyAMA0 note 1 60 100`: one note must be heard.

If the lines are printed but nothing is heard, see [Solve a problem](../guides/troubleshooting.md#a-din-output-is-silent).

## Good to know
- **DIN is much slower than USB:** about 1 ms per note or CC. The notes of a chord leave one after the other, which is not audible with a few notes.
- If more is sent than the cable can carry, nothing is lost: it arrives late. A long SysEx message delays the notes that follow it.
- MidiWeaver cannot see whether something is connected to the socket.
- `midiweaver ports` does not list it.
