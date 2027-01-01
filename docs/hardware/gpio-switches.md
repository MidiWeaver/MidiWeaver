# Switches wired directly to the Pi

**Not yet tried on a real Pi.**

For a few switches or buttons, no chip is needed. For more, or to keep the pins of the Pi for something else, use an [MCP23017](mcp23017.md).

## Parts
- 1 to 17 switches or buttons; no resistor is needed for wires under about 20 cm. For longer ones, add 10 kΩ ([brown, black, orange, gold](README.md#resistor-colours)) from the pin to 3.3 V.

## Wiring
Read [Before wiring](README.md#before-wiring) first. Schematic: [PDF](../../hardware/gpio-switches/gpio-switches.pdf). On a [breadboard](README.md#breadboard-layouts):

![Switches of the Pi on a breadboard](../../hardware/gpio-switches/gpio-switches-breadboard.svg)

Each switch goes between a free pin and ground. MidiWeaver turns on the pull-ups of the Pi.

When everything is wired, [check it and power the Pi on](README.md#power-on): it supplies the circuit.

### Free pins
They are the same on the Pi 3, 3+, 4 and 5. Numbers in parentheses are the physical pins.

| GPIO | Free unless you use |
|---|---|
| 5 (29), 6 (31), 12 (32), 13 (33), 22 (15), 23 (16), 24 (18), 25 (22), 26 (37), 27 (13) | – |
| 4 (7) | a 1-Wire sensor |
| 17 (11) | an MCP23017, wired as in its guide |
| 16 (36), 18 (12), 19 (35), 20 (38), 21 (40) | a sound card on the header, or the second SPI bus |

Ground is on pins 6, 9, 14, 20, 25, 30, 34 and 39.

GPIO2 and 3 (I2C), 7 to 11 (SPI), 14 and 15 (DIN input and output) also work if their function is off in the settings of the Pi. GPIO0 and 1 are refused: they identify the boards plugged on the header.

A pin used twice in `hardware.toml`, or by the SPI, I2C or serial port that it declares, is an error. MidiWeaver does not know what other software or a sound card uses.

## Configuration

```toml
[inputs.button]
type = "switch"
pin = "GPIO13"
```

There is no `chip`, `bus` or `interrupt`. `debounce_ms` works as on an [MCP23017](mcp23017.md#configuration). Your user must be in the `gpio` group (`groups`).

## Check
1. Copy the example `14-wired-encoder`. For a switch alone, remove `[inputs.encoder]` from `hardware.toml` and its route from `setup.toml`. Set `device` of the output.
2. Run `midiweaver monitor <folder>` and press the switch: `on` when it closes, `off` when it opens. Bounces are shown too.
3. Press it many times, then stop with Ctrl-C: the [last lines](../reference/commands.md#monitor) say whether `debounce_ms` is enough.
4. Run `midiweaver run <folder> --log-events` and press it again: one note on and one note off each time.
