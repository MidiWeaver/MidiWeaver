# Hardware sources

Untested: nothing here has been built yet.

Each hardware component has its folder, with the same files:

- `<name>.kicad_sch` and `<name>.kicad_pro`: the schematic, for KiCad 7 or later. It is the reference for the parts and the connections.
- `<name>.pdf`: the same drawing, to read without KiCad.
- `<name>-breadboard.svg`: a layout for a breadboard.

| Component | Folder | PDF | Breadboard |
|---|---|---|---|
| MIDI DIN output (serial port) | [midi-din-out](midi-din-out) | [PDF](midi-din-out/midi-din-out.pdf) | [SVG](midi-din-out/midi-din-out-breadboard.svg) |
| MIDI DIN input (serial port) | [midi-din-in](midi-din-in) | [PDF](midi-din-in/midi-din-in.pdf) | [SVG](midi-din-in/midi-din-in-breadboard.svg) |
| Potentiometers on an MCP3008 (SPI) | [mcp3008-potentiometers](mcp3008-potentiometers) | [PDF](mcp3008-potentiometers/mcp3008-potentiometers.pdf) | [SVG](mcp3008-potentiometers/mcp3008-potentiometers-breadboard.svg) |
| Switches on an MCP23017 (I2C) | [mcp23017-switches](mcp23017-switches) | [PDF](mcp23017-switches/mcp23017-switches.pdf) | [SVG](mcp23017-switches/mcp23017-switches-breadboard.svg) |
| Encoders on an MCP23017 (I2C) | [mcp23017-encoders](mcp23017-encoders) | [PDF](mcp23017-encoders/mcp23017-encoders.pdf) | [SVG](mcp23017-encoders/mcp23017-encoders-breadboard.svg) |
| Switches on the Pi (GPIO) | [gpio-switches](gpio-switches) | [PDF](gpio-switches/gpio-switches.pdf) | [SVG](gpio-switches/gpio-switches-breadboard.svg) |
| Encoders on the Pi (GPIO) | [gpio-encoders](gpio-encoders) | [PDF](gpio-encoders/gpio-encoders.pdf) | [SVG](gpio-encoders/gpio-encoders-breadboard.svg) |
| On/off pedal on the Pi (GPIO) | [sustain-pedal](sustain-pedal) | [PDF](sustain-pedal/sustain-pedal.pdf) | [SVG](sustain-pedal/sustain-pedal-breadboard.svg) |
| Half-damper pedal on an MCP3008 (SPI) | [half-damper-pedal](half-damper-pedal) | [PDF](half-damper-pedal/half-damper-pedal.pdf) | [SVG](half-damper-pedal/half-damper-pedal-breadboard.svg) |

Build those you need. Several drawings use the same 3.3 V and ground pins: pins 17 and 14 are the same supply. Of the identical parts, the first and the last are drawn, such as CH0 and CH7; the others are wired the same way. `examples/02-gpio` and `examples/14-wired-encoder` use the first ones. The switches and the encoders share the pins of the Pi or of the chip: to mix them, change the pins of some.

The chips are in DIP packages and the other parts are through-hole, to [suit a breadboard](../docs/hardware/README.md#choosing-the-parts). Their footprints are in the schematics, except those of the connectors, potentiometers, switches and encoders, which depend on the model.

These are designs for [after v1](../docs/design.md#cv-and-gate), which MidiWeaver does not support yet:

| Component | Folder | PDF | Breadboard |
|---|---|---|---|
| CV input, 0 to 5 V (MCP6002 and MCP3008, SPI) | [cv-input](cv-input) | [PDF](cv-input/cv-input.pdf) | [SVG](cv-input/cv-input-breadboard.svg) |
| Gate input (GPIO) | [gate-input](gate-input) | [PDF](gate-input/gate-input.pdf) | [SVG](gate-input/gate-input-breadboard.svg) |

## Change a schematic
The steps to add a circuit, and the conventions, are in [midiweaver-circuit](../.claude/skills/midiweaver-circuit/SKILL.md), a skill for Claude Code that can also be read as a guide.

The breadboard layouts are drawn by [breadboard.py](breadboard.py): change the layout there. Then draw the PDFs and the layouts again, and check everything:

```sh
hardware/kicad.sh python3 hardware/check.py --write
```

[kicad.sh](kicad.sh) runs a command in the official image of KiCad, so it needs Docker but not KiCad. The PDFs show the version of KiCad: always export them with this one. Without `--write`, nothing is changed.

[check.py](check.py) looks for mistakes in:

| | What it checks |
|---|---|
| Schematics | the electrical rules of KiCad (ERC), with an exact list of the pins left open for the parts that are not drawn |
| Parts | the pins are those of the KiCad library; DIP or through-hole packages only |
| Files | each circuit has its folder, with all its files |
| Drawings | the PDFs and the layouts are up to date; a layout has the connections of its schematic |
| Guides | how the circuit is supplied, wiring tables, pin names and numbers, lists of parts, colours of the resistors |
| Rules | no 5 V from the Pi, 100 nF for each chip; the pins, buses and addresses of the examples are those of the schematics |

It proves neither that the values are right, nor that a circuit works: check them against the datasheets, and measure.

[test_check.py](test_check.py) makes one mistake at a time in a copy, and checks that `check.py` sees it.

## The drawings
`PWR_FLAG` is not a part: it tells KiCad that the Pi supplies this wire.

The schematics use a 40-pin header symbol named after the Pi 2 and 3: the pins used are the same on the Pi 3, 3+, 4 and 5.

Step-by-step instructions are in [docs/hardware/](../docs/hardware/README.md). There is no printed circuit board yet.

## License
Copyright the MidiWeaver contributors. The files of this folder are licensed under the CERN Open Hardware Licence Version 2 - Strongly Reciprocal ([CERN-OHL-S-2.0](LICENSE)). You may build, modify and sell what they describe, as long as you share your changes to the design under the same licence. Source location: https://github.com/MidiWeaver/MidiWeaver

The component symbols come from the KiCad libraries (CC-BY-SA 4.0, with an exception for designs that use them).
