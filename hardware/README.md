# Hardware sources

Untested: nothing here has been built yet.

- `midiweaver.kicad_sch`: how potentiometers (MCP3008) and switches (MCP23017) connect to the Pi. It draws the first and last of each (CH0 and CH7, GPA0 and GPB6); the others are wired the same way. `examples/02-gpio` uses the first ones. KiCad 7 or later.
- `midiweaver.pdf`: the same drawing, to read without KiCad. Export it again after changing the schematic:

```sh
kicad-cli sch export pdf -o hardware/midiweaver.pdf hardware/midiweaver.kicad_sch
```

The drawing uses a 40-pin header symbol named after the Pi 2 and 3: the pins used are the same on the Pi 3, 3+, 4 and 5.

Step-by-step instructions are in [docs/hardware.md](../docs/hardware.md). There is no printed circuit board yet.

The component symbols come from the KiCad libraries (CC-BY-SA 4.0, with an exception for designs that use them).
