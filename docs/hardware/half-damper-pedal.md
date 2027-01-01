# Half-damper pedals

**Not yet tried on a real Pi.**

The Yamaha FC3A is not a switch: it follows the foot, like the damper pedal of a piano. Inside, a potentiometer gives its position. It therefore needs an MCP3008, like any [potentiometer](mcp3008.md). For a pedal with a switch, such as the Yamaha FC4A or the M-Audio SP-2, see [On/off pedals](sustain-pedal.md).

Yamaha does not publish its wiring. This circuit follows [measurements of the FC3](https://arachsys.github.io/montage/pedals) and an [FC3A opened by its owner](https://forum.modartt.com/viewtopic.php?id=7992), which agree. [Measure yours](#measure-the-pedal) before plugging it in.

## Parts
- 1 MCP3008-I/P, the [DIP version](README.md#choosing-the-parts)
- 1 stereo socket for a 6.35 mm jack: it has a lug for the ring
- 2 capacitors, 100 nF: one between VDD and ground, next to the chip, the other between CH0 and ground
- 1 resistor, 220 Ω ([red, red, brown, gold](README.md#resistor-colours))
- 1 resistor, 1 kΩ ([brown, black, red, gold](README.md#resistor-colours))
- 1 resistor, 100 kΩ ([brown, black, yellow, gold](README.md#resistor-colours))

One chip reads up to 8 pedals and potentiometers. Each other pedal needs its own socket, its three resistors, a 100 nF capacitor, and another channel.

## Measure the pedal
With the pedal on the table and plugged into nothing, measure the resistance between the parts of its plug:

| Between | Expected |
|---|---|
| tip and sleeve | about 10 kΩ, whether the pedal is up or down |
| ring and sleeve | falls while you press |
| tip and ring | rises while you press |

If the last two are the other way round, the circuit is the same: only the [configuration](#configuration) changes. If the first one changes while you press, do not use this circuit: the wiring of this pedal is different.

## Wiring
Read [Before wiring](README.md#before-wiring) first. Schematic: [PDF](../../hardware/half-damper-pedal/half-damper-pedal.pdf). On a [breadboard](README.md#breadboard-layouts):

![Socket for a half-damper pedal and MCP3008 on a breadboard](../../hardware/half-damper-pedal/half-damper-pedal-breadboard.svg)

| MCP3008 | Pi 3, 3+, 4 and 5 |
|---|---|
| VDD (16), VREF (15) | 3.3 V (1) |
| AGND (14), DGND (9) | GND (6) |
| CLK (13) | SCLK (23) |
| DOUT (12) | MISO (21) |
| DIN (11) | MOSI (19) |
| CS (10) | CE0 (24) |

Find the lugs of the socket with a multimeter that beeps, and a stereo cable plugged in: the tip, the ring and the sleeve of its other end show which lugs are theirs.

| Jack socket | Through | Pi 3, 3+, 4 and 5 |
|---|---|---|
| tip | 220 Ω | 3.3 V (1) |
| ring | 100 kΩ | 3.3 V (1) |
| sleeve | – | GND (6) |

| Jack socket | Through | MCP3008 |
|---|---|---|
| ring | 1 kΩ | CH0 (1) |

- **220 Ω**: a plug that goes in joins the lugs for a moment. This resistor then limits the current to 15 mA. Do not leave it out.
- **100 kΩ**: with nothing plugged in, the pedal reads as released.
- **1 kΩ** protects the chip, and the capacitor on CH0 keeps the value steady.

When everything is wired, [check it and power the Pi on](README.md#power-on): it supplies the circuit, and the pedal needs nothing else. [Enable SPI](mcp3008.md#enable-spi) if it is not done yet.

## Configuration

```toml
[inputs.sustain]
type = "adc"
chip = "mcp3008"
bus = "spi0.0"
channel = 0         # CH0
icon = "pedal"
# Released above 0.8, fully down below 0.2.
through = [{ node = "curve", in = [0, 0.2, 0.8, 1], out = [1, 1, 0, 0] }]
```

The value falls while the pedal goes down, and it may not reach 0 nor 1. The [`curve`](../nodes/curve.md) turns it the right way round, and makes sure that a released pedal gives 0 and a pedal held down gives 1. These numbers are wide on purpose: [adjust them](#adjust-the-travel).

If your pedal rises when you press it, use `out = [0, 0, 1, 1]`.

To send it as a sustain pedal, in `setup.toml`:

```toml
[[routes]]
from = "sustain"
use = "to_cc"
params = { cc = 64, channel = 1 }
to = "synth"
```

Many synthesizers only know on and off on CC 64, from 64. For a clean on and off, add [`to_on_off`](../nodes/to_on_off.md) after the curve: `{ node = "to_on_off" }`.

## Adjust the travel
1. Run `midiweaver monitor <folder>`. It shows the value before `through`, such as `raw 512, 0.50`.
2. Note the second number with the pedal up, then fully down: for example 0.96 and 0.05.
3. Leave a small margin inside: here `in = [0, 0.1, 0.9, 1]`. The order is always from the smallest to the largest.

To make the sound change earlier or later in the travel, move these two points.

## Check
1. Copy the example `29-pedals`. For this pedal alone, remove `[inputs.sostenuto]` and `[inputs.soft]` from `hardware.toml`, and their routes from `setup.toml`. Set `device` of the keyboard and of the output.
2. Run `midiweaver monitor <folder>` with nothing plugged in: the raw value is at least 1020.
3. Plug the pedal in and press it slowly: the value falls steadily. [Adjust the travel](#adjust-the-travel).
4. Leave it still for a minute, released, then half way: nothing must be printed. If not, raise [`deadband`](mcp3008.md#configuration).
5. Run `midiweaver run <folder> --log-events`. CC 64 is 0 with the pedal up, 127 with the pedal down, and takes the values in between.

## Good to know
- The pedal sends its position when MidiWeaver starts.
- Plug it in while you are not playing: its value may jump while the plug goes in.
- An on/off pedal does not work in this socket: it reads as held down all the time.
- An expression pedal with the same wiring, moving contact on the ring, works too. Its `curve` is not the same.
