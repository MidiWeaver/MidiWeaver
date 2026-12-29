# Hardware

**None of this has been tried on a real Pi yet.**

| Component | For | Connects by |
|---|---|---|
| [USB MIDI devices](usb-midi.md) | keyboards, controllers, synthesizers | USB |
| [MCP3008](mcp3008.md) | up to 8 potentiometers | SPI |
| [MCP23017](mcp23017.md) | up to 14 switches | I2C |

MidiWeaver supports the Raspberry Pi 3, 3+, 4 and 5, with Raspberry Pi OS 64-bit (Bookworm or later). The 40-pin header and the pins used are the same on all of them.

The MCP3008 and the MCP23017 are independent: build one, the other or both. Each has its own [KiCad schematic](../../hardware/README.md).

## Before wiring
- Power the Pi off.
- Use 3.3 V only. **5 V on a pin of the Pi can destroy it.**
- Put a 100 nF capacitor next to each chip.
- Check the pins against the datasheets.

In the wiring tables, numbers in parentheses are physical pins, of the DIP package or of the Pi header.

## Not supported yet
MIDI sockets (DIN) wired to the Pi, encoders, screens and LEDs. For DIN devices, use a USB-to-MIDI interface.
