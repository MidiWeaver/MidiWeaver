# Hardware

**None of this has been tried on a real Pi yet.**

| Component | For | Connects by |
|---|---|---|
| [USB MIDI devices](../midi/usb.md) | keyboards, controllers, synthesizers | USB |
| [Bluetooth MIDI devices](../midi/bluetooth.md) | keyboards, controllers | the Bluetooth of the Pi |
| [MIDI DIN output](../midi/din-out.md) | a synthesizer, a drum machine or a computer | serial port |
| [MIDI DIN input](../midi/din-in.md) | a keyboard, a drum machine | serial port |
| [MCP3008](mcp3008.md) | up to 8 potentiometers | SPI |
| [MCP23017](mcp23017.md) | up to 14 switches | I2C |
| [Switches on the Pi](gpio-switches.md) | up to 17 switches | GPIO |
| [On/off pedals](sustain-pedal.md) | a sustain pedal with a switch, such as the Yamaha FC4A or the M-Audio SP-2 | GPIO |
| [Half-damper pedals](half-damper-pedal.md) | a pedal that follows the foot, such as the Yamaha FC3A | SPI, with an MCP3008 |
| [Encoders](encoders.md) | up to 5 on the Pi, 4 per MCP23017 | GPIO or I2C |

MidiWeaver supports the Raspberry Pi 3, 3+, 4 and 5, with Raspberry Pi OS 64-bit (Bookworm or later). The 40-pin header and the pins used are the same on all of them.

To choose between the first four, see [Connect a MIDI device](../midi/README.md).

These circuits are independent, as long as they do not use the same pins: build those you need. Each has its own [KiCad schematic](../../hardware/README.md).

## Choosing the parts
Everything can be tried on a breadboard, without a printed circuit board. The same chips are also sold in much smaller surface-mount (SMD) packages, which do not fit one. Check the end of the reference:

| Chip | On a breadboard | Not these |
|---|---|---|
| MCP3008 | `MCP3008-I/P`, DIP-16 | `-I/SL` (SOIC) |
| MCP23017 | `MCP23017-E/SP`, DIP-28 | `-E/SO`, `-E/SS`, `-E/ML` |
| H11L1 | `H11L1M`, DIP-6 | `H11L1SM`, `H11L1SR2M` |

- Shops may write PDIP or SPDIP for DIP. The resistors, capacitors and diodes are through-hole parts, with long legs.
- A DIP chip goes across the middle gap of the breadboard. A notch or a dot marks the side of pin 1; the pins are then numbered counterclockwise, seen from above.
- Female-to-male jumper wires connect the header of the Pi to the breadboard.
- The pins of a DIN socket, and the lugs of most jack sockets, do not line up with the holes of a breadboard: solder wires to them.

## Resistor colours
The bands give the value. The last one stands a little apart: read from the other end. Resistors of 5 % have four bands, those of 1 % have five:

| Value | 5 %, four bands | 1 %, five bands |
|---|---|---|
| 10 Ω | brown, black, black, gold | brown, black, black, gold, brown |
| 33 Ω | orange, orange, black, gold | orange, orange, black, gold, brown |
| 220 Ω | red, red, brown, gold | red, red, black, black, brown |
| 470 Ω | yellow, violet, brown, gold | yellow, violet, black, black, brown |
| 1 kΩ | brown, black, red, gold | brown, black, black, brown, brown |
| 10 kΩ | brown, black, orange, gold | brown, black, black, red, brown |
| 100 kΩ | brown, black, yellow, gold | brown, black, black, orange, brown |

Some colours look alike, such as red and orange: check with a multimeter. A resistor works in either direction.

## Breadboard layouts
Each guide shows a layout for a breadboard of 400 holes, with every part and wire. It is a proposal: other places work, as long as the connections are the same. In the drawings:

- The five holes of a column, a to e or f to j, are joined inside the breadboard. The middle gap separates them.
- Each + or − rail is one long line, with groups of five holes. The groups are not in the same columns on all breadboards: use the nearest hole of the same rail. On larger breadboards, the rails are often cut in the middle: add a wire across the cut.
- `e5` is the hole of row e in column 5.
- Any free hole of the same column, or of the same rail, does the same.
- As in the schematics, only the first and the last of several identical parts are drawn.

## Which pins are free?
The [web page](../guides/web.md#devices-add-a-knob-a-pedal-a-synthesizer) draws the header of the Pi with what already uses it. *Add something wired* lists the wires to make, then writes the configuration.

## Before wiring
- Power the Pi off.
- Use 3.3 V only. **5 V on a pin of the Pi can destroy it.**
- Put a 100 nF capacitor next to each chip: a ceramic one, with legs 2.54 mm apart.
- Check the pins against the datasheets.

In the wiring tables, numbers in parentheses are physical pins, of the DIP package or of the Pi header.

## Power on
**The Pi supplies all these circuits**, with 3.3 V and ground from its header. The Pi itself keeps its usual USB power supply. Plug nothing else into the breadboard: neither a battery nor another power supply. In the drawings, the + rail is 3.3 V and the − rail is ground; switches and encoders wired to the Pi only use the − rail.

1. With the Pi still off, compare each wire with the drawing and the tables.
2. Measure between the + and the − rails with a multimeter that beeps on a short circuit: it must not beep. If it does, look for two legs in the same column, or a wire in the wrong rail.
3. Plug the power supply of the Pi in.
4. Measure the voltage between the two rails: 3.2 to 3.4 V. **Unplug the Pi at once** if it is higher, if a part gets hot, or if the Pi does not start.

To change anything afterwards, run `sudo poweroff`, then unplug the Pi.

## Not supported yet
Screens and LEDs.
