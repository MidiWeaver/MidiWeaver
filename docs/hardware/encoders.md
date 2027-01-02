# Encoders wired to the Pi

**Not yet tried on a real Pi.**

An encoder turns without stopping. It only gives clicks, and each click [moves the value in use](../guides/encoders.md#where-it-starts-from), so the sound never jumps. Most encoders also have a button, pressed with the axis.

There are two ways to wire them:

| | Directly on the Pi | On an MCP23017 |
|---|---|---|
| Schematic | [PDF](../../hardware/gpio-encoders/gpio-encoders.pdf) | [PDF](../../hardware/mcp23017-encoders/mcp23017-encoders.pdf) |
| Extra parts | none | the [MCP23017](mcp23017.md) and its capacitor |
| Encoders with a button | up to 5 | up to 4 per chip |
| When turned quickly | every change is seen | may miss some: better for settings that move slowly |

## Parts
- Mechanical encoders with 2 contacts, bare (such as the EC11) or on a module (such as the KY-040). Optical encoders are not covered.
- No resistor for short wires. For wires over about 20 cm, or if the clicks are wrong, add 10 kΩ ([brown, black, orange, gold](README.md#resistor-colours)) from A and from B to 3.3 V.

**The + of a module goes to 3.3 V, never to 5 V:** its resistors would put 5 V on the pins of the Pi. A module without the + wire can miss clicks.

| Bare encoder | Module | Goes to |
|---|---|---|
| A | CLK | the first of `pins` |
| B | DT | the second of `pins` |
| C (middle) and one side of the button | GND | GND |
| the other side of the button | SW | `pin` of the button |
| – | + | 3.3 V (17) |

Read [Before wiring](README.md#before-wiring) first.

## Directly on the Pi
The pins are the same on the Pi 3, 3+, 4 and 5. These groups work with an [MCP3008](mcp3008.md) and a [DIN output](../midi/din-out.md); numbers in parentheses are the physical pins.

| Encoder | A | B | Button |
|---|---|---|---|
| 1 | GPIO5 (29) | GPIO6 (31) | GPIO13 (33) |
| 2 | GPIO4 (7) | GPIO17 (11) | GPIO27 (13) |
| 3 | GPIO22 (15) | GPIO23 (16) | GPIO24 (18) |
| 4 | GPIO25 (22) | GPIO12 (32) | GPIO16 (36) |
| 5 | GPIO26 (37) | GPIO20 (38) | GPIO21 (40) |

Ground is on pins 6, 9, 14, 20, 25, 30, 34 and 39. Any other [free pin](gpio-switches.md#free-pins) will do. GPIO17 is also the usual interrupt of an MCP23017: use another one for either.

On a [breadboard](README.md#breadboard-layouts):

![Encoders of the Pi on a breadboard](../../hardware/gpio-encoders/gpio-encoders-breadboard.svg)

```toml
[inputs.encoder]
type = "encoder"
pins = ["GPIO5", "GPIO6"]

[inputs.push]
type = "switch"
pin = "GPIO13"
```

Your user must be in the `gpio` group (`groups`).

## On an MCP23017
Wire the chip and turn I2C on as for [switches](mcp23017.md#wiring). Switches and encoders can share it.

| Encoder | A | B | Button |
|---|---|---|---|
| 1 | GPA0 (21) | GPA1 (22) | GPA2 (23) |
| 2 | GPA3 (24) | GPA4 (25) | GPA5 (26) |
| 3 | GPB0 (1) | GPB1 (2) | GPB2 (3) |
| 4 | GPB3 (4) | GPB4 (5) | GPB5 (6) |

Keep A and B of an encoder on the same side, GPA or GPB: they are then read together.

On a [breadboard](README.md#breadboard-layouts), **with the notch of the chip on the right**:

![MCP23017 and encoders on a breadboard](../../hardware/mcp23017-encoders/mcp23017-encoders-breadboard.svg)

```toml
[inputs.encoder]
type = "encoder"
chip = "mcp23017"
bus = "i2c-1"
pins = ["GPA0", "GPA1"]
interrupt = "GPIO17"     # the Pi pin wired to INTA
```

Reading the chip takes about 0.8 ms at the default I2C speed of 100 kHz, by calculation. If clicks are lost, add `dtparam=i2c_arm_baudrate=400000` to `/boot/firmware/config.txt` and reboot: this takes about 0.2 ms.

When everything is wired, [check it and power the Pi on](README.md#power-on): it supplies the circuit.

## Settings

| Key | Purpose |
|---|---|
| `steps` | clicks from one end to the other, 64 by default. See [Choose how fast it goes](../guides/encoders.md#4-choose-how-fast-it-goes) |
| `as` | `unipolar` (default), `bipolar` or `selector`, one position per click |
| `clicks_per_pulse` | 1 by default; 2 or 4 for encoders that have more clicks than pulses |

The datasheet gives the clicks (*detents*) and the pulses per turn: 20 and 20 make 1, 30 and 15 make 2.

## Check
1. Copy the example `14-wired-encoder`, and set your `pins`.
2. Run `midiweaver monitor <folder>`, turn slowly by 10 clicks to the right, then press Ctrl-C.
3. It must have printed `right` 10 times, and count them at the end.

| It shows | Do |
|---|---|
| `left` | exchange the two `pins` |
| 5 for 10 clicks | `clicks_per_pulse = 2` |
| 20 for 10 clicks | lower `clicks_per_pulse` |
| nothing | check the ground of C and the two wires |
| a few in the wrong direction, or missing | shorter wires, or the 10 kΩ resistors |

Then run `midiweaver run <folder> --log-events`: CC 74 starts at 38 and moves by about 2 per click.

## Good to know
- The bounces of the contacts cancel out: there is nothing to set.
- Turning faster does not make the steps larger. Lower `steps` if it takes too many turns.
- An encoder sends nothing at startup, and its value is lost when MidiWeaver stops.
