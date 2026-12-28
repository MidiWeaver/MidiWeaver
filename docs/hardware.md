# Wiring (untested)

Power the Pi off before wiring. Use 3.3 V only. Put a 100 nF capacitor next to each chip. Check pins against the datasheets. Numbers in parentheses are physical pins (DIP package or Pi header). The same wiring is drawn in [hardware/](../hardware/README.md), one schematic per chip.

## MCP3008 (SPI, potentiometers)
Schematic: [PDF](../hardware/mcp3008-potentiometers.pdf).

| MCP3008 | Pi |
|---|---|
| VDD (16), VREF (15) | 3.3 V (1) |
| AGND (14), DGND (9) | GND (6) |
| CLK (13) | SCLK (23) |
| DOUT (12) | MISO (21) |
| DIN (11) | MOSI (19) |
| CS (10) | CE0 (24) |

10 kΩ linear pots: ends to 3.3 V and ground, wiper to CH0..CH7 (pins 1..8). Set `deadband` or leave unused channels out of `hardware.toml`: an unconnected input reads noise.

The 40-pin header and these pins are the same on Raspberry Pi 3, 3+, 4 and 5.

### Enable and run
1. Enable SPI, then reboot: `sudo raspi-config`, *Interface Options*, *SPI*.
2. Check that `/dev/spidev0.0` exists and that your user is in the `spi` group (`groups`).
3. In `hardware.toml`, a pot on CH0 with CS on CE0 is `bus = "spi0.0"`, `channel = 0`. With CS wired to CE1 (pin 26) instead, use `spi0.1`.
4. To try a pot alone, copy `examples/02-gpio` and remove `[inputs.button]` from `hardware.toml` and its route from `patch.toml`. Set `device` of the output (see [midi-usb.md](midi-usb.md#run)).
5. `midiweaver run <dir> --log-events`, then turn the pot: each change is printed. Turn it fully both ways: the values must reach 0 and 127.

Each pot sends its position when the engine starts. An output plugged in later does not receive it until the pot moves.

## MCP23017 (I2C, switches)
Schematic: [PDF](../hardware/mcp23017-switches.pdf).

| MCP23017 | Pi |
|---|---|
| VDD (9), RESET (18) | 3.3 V (17) |
| VSS (10), A0..A2 (15..17) | GND (9) |
| SCL (12) | SCL (5) |
| SDA (13) | SDA (3) |
| INTA (20) | GPIO17 (11) |

Switches between a pin and ground, without a resistor: the engine turns on the chip's pull-ups. Do not use GPA7 or GPB7: Microchip now specifies them as outputs only, reportedly because a change on one of them, used as an input, can corrupt the I2C data line (SDA). Wire INTA only: it also signals port B.

The 40-pin header and these pins are the same on Raspberry Pi 3, 3+, 4 and 5.

### Enable and run
1. Enable I2C, then reboot: `sudo raspi-config`, *Interface Options*, *I2C*.
2. Check that your user is in the `i2c` and `gpio` groups (`groups`).
3. Check that the chip answers at 0x20: `sudo apt install i2c-tools`, then `i2cdetect -y 1`.
4. `examples/02-gpio` expects a switch on GPA0 (pin 21), INTA on GPIO17 and a pot on CH0. Set `device` of its output (see [midi-usb.md](midi-usb.md#run)).
5. `midiweaver run <dir> --log-events`, then press the switch: one note on when it closes, one note off when it opens. If it reacts about half a second late, check the INTA wire. If one press gives several notes, raise `debounce_ms`.

## MIDI DIN (after v0)
- 3.3 V out: pin 4 to 3.3 V through 33 Ω, pin 5 to TX through 10 Ω (preferably buffered), pin 2 to ground.
- In: optocoupler (e.g. H11L1), 220 Ω series resistor, protection diode; pin 2 not grounded.
- Never 5 V on RX. UART at 31250 baud, serial console disabled; setup depends on the Pi model.
