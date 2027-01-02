# MIDI DIN input

**Not yet tried on a real Pi.**

A round 5-pin MIDI IN socket wired to the Pi, for a keyboard, a drum machine or any device with a MIDI OUT. It shares the serial port of the [DIN output](din-out.md): you can build either or both.

## Parts
- 1 female DIN socket, 5 pins at 180° (sold for MIDI)
- 1 H11L1M optocoupler, the [DIP version](../hardware/README.md#choosing-the-parts) of the H11L1
- 1 diode, 1N4148
- 1 resistor, 220 Ω, 0.25 W ([red, red, brown, gold](../hardware/README.md#resistor-colours))
- 1 resistor, 470 Ω, 0.25 W ([yellow, violet, brown, gold](../hardware/README.md#resistor-colours))
- 1 capacitor, 100 nF

The optocoupler passes the signal as light: no current flows between the device and the Pi, which avoids hum and protects both. Many drawings on the web use a 6N138, which is made for 5 V. The H11L1 works at 3.3 V.

These values were calculated, not measured. **Check the pins and the limits of the H11L1 against its datasheet before wiring.**

## Wiring
Read [Before wiring](../hardware/README.md#before-wiring) first. Schematic: [PDF](../../hardware/midi-din-in/midi-din-in.pdf). On a [breadboard](../hardware/README.md#breadboard-layouts):

![MIDI DIN input on a breadboard](../../hardware/midi-din-in/midi-din-in-breadboard.svg)

From the socket to the optocoupler:

| DIN socket | Through | H11L1 |
|---|---|---|
| 4 | 220 Ω | 1 |
| 5 | – | 2 |
| 1, 2 and 3 | – | not connected |

The diode goes between pins 1 and 2 of the H11L1, **with its ring on the side of pin 1**. It protects the optocoupler if a cable is wired the wrong way round.

From the optocoupler to the Pi:

| H11L1 | Pi 3, 3+, 4 and 5 |
|---|---|
| 6 | 3.3 V (1) |
| 5 | GND (6) |
| 4 | GPIO15, RXD (10) |
| 3 | not connected |

- The 470 Ω resistor goes between pin 4 of the H11L1 and **3.3 V, never 5 V**: 5 V there can destroy the Pi.
- The capacitor goes between pins 6 and 5 of the H11L1, next to it.
- **The pins of the socket are not in order.** Seen from the back, where the wires are soldered, with the notch at the top, they go 1, 4, 2, 5, 3 from left to right. From the front, it is the mirror image: 3, 5, 2, 4, 1. The numbers are usually moulded next to them: trust those.
- Leave pin 2 free, and do not connect the metal shell to the Pi: they would join the ground of the device to that of the Pi.
- If pins 1 and 6 of the Pi are taken by another component, use 3.3 V (17) and GND (14): they are the same supply.

When everything is wired, [check it and power the Pi on](../hardware/README.md#power-on): it supplies the circuit.

## Enable the serial port
Follow [the same steps](din-out.md#enable-the-serial-port) as for the output. Once is enough for both.

## Configuration

```toml
[inputs.keyboard]
type = "midi_din"
```

| Key | Purpose |
|---|---|
| `port` | another serial port, such as `"ttyAMA2"`; `"ttyAMA0"` by default |

It is used like a [USB device](usb.md): in routes, and as the `source` of the knobs, pads and buttons of the device. The example `15-midi-din` uses both sockets.

## Check
1. Connect the socket to the MIDI OUT of a keyboard.
2. Copy the example `15-midi-din`, and run `midiweaver monitor <folder>`.
3. Play a key: `note on` must be printed, then `note off`.

If nothing is printed, see [Solve a problem](../guides/troubleshooting.md#a-din-input-receives-nothing).

**With no other device**, if you built both sockets: connect one to the other with a MIDI cable, stop `run`, then

```sh
midiweaver latency ttyAMA0 ttyAMA0
```

All 1000 messages must come back. Remove the cable afterwards: with a route from the input to the output, each message would go round for ever.

## Good to know
- **Unplugging is only seen with some devices**, those that send Active Sensing all the time. When it stops, MidiWeaver prints that the device is off or unplugged, and releases its notes, its sustain pedal, its pitch bend and its aftertouch. With the others, a note held when the cable is pulled out keeps sounding until you use the [panic](../reference/commands.md#run).
- **DIN is much slower than USB:** a note or a CC takes about 1 ms to arrive.
- The Pi 3 and 3+ have one serial port that suits MIDI. The Pi 4 and 5 can have more, chosen with `port`; this guide does not cover them.
- `midiweaver ports` does not list it.
