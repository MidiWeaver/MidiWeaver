# Wiring (untested)

Power the Pi off before wiring. Use 3.3 V only. Put a 100 nF capacitor next to each chip. Check pins against the datasheets. Numbers in parentheses are physical pins (DIP package or Pi header).

## MCP3008 (SPI, potentiometers)
| MCP3008 | Pi |
|---|---|
| VDD (16), VREF (15) | 3.3 V (1) |
| AGND (14), DGND (9) | GND (6) |
| CLK (13) | SCLK (23) |
| DOUT (12) | MISO (21) |
| DIN (11) | MOSI (19) |
| CS (10) | CE0 (24) |

10 kΩ linear pots: ends to 3.3 V and ground, wiper to CH0..CH7 (pins 1..8).

## MCP23017 (I2C, switches)
| MCP23017 | Pi |
|---|---|
| VDD (9), RESET (18) | 3.3 V (17) |
| VSS (10), A0..A2 (15..17) | GND (9) |
| SCL (12) | SCL (5) |
| SDA (13) | SDA (3) |
| INTA (20) | GPIO17 (11) |

Switches between a pin and ground. Do not use GPA7 or GPB7 (output only). Enable SPI and I2C, then check address 0x20 with `i2cdetect -y 1`.

## MIDI DIN (after v0)
- 3.3 V out: pin 4 to 3.3 V through 33 Ω, pin 5 to TX through 10 Ω (preferably buffered), pin 2 to ground.
- In: optocoupler (e.g. H11L1), 220 Ω series resistor, protection diode; pin 2 not grounded.
- Never 5 V on RX. UART at 31250 baud, serial console disabled; setup depends on the Pi model.
