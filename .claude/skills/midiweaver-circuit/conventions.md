# Conventions

The rules for the circuits and for what is delivered. They do not depend on the tools.

## Parts
- **For a breadboard:** chips in DIP packages, other parts through-hole, transistors in TO-92, regulators in TO-220. Never surface-mount (SMD). A module with pins, such as a Raspberry Pi Pico, is allowed.
- **Exact references** for chips, transistors and diodes: `MCP6002-I/P` and not `MCP6002`, as the end often decides the package.
- **Common values.** Resistors from the E12 series, 5 % or 1 %, 0.25 W unless calculated otherwise. Use the same value again rather than a new one when the circuit allows it.
- **Ratings:** capacitors for twice the voltage they see, at least; resistors for twice the power. Always give the voltage of a polarised capacitor.
- Neither prices nor shops: they go out of date.

## References
| Prefix | Part |
|---|---|
| `R`, `C`, `D`, `F`, `Q` | resistor, capacitor, diode or LED, fuse, transistor |
| `U` | chip, regulator, module |
| `J` | connector |
| `SW`, `RV` | switch, potentiometer |
| `W` | wire of the breadboard; not in the schematic |

A reference is the same everywhere: schematic, breadboard, lists, guide.

## Schematic
- Format of KiCad 7. Later versions open it; the reverse is not true.
- Parts are joined by wires. A name on a wire helps to read, but never replaces the wire.
- Inputs on the left and outputs on the right when the circuit allows it; supply at the top, ground at the bottom. Dashed frames around the parts that work together.
- Every pin is wired, or declared free one by one. An unused half of an op-amp is wired as a follower to a fixed voltage, not left open.
- The title block gives the title and the status, and the licence if the user has chosen one.

## Breadboard
- The values, the pins and the colours come from the schematic.
- The top and bottom ground rails are joined when both are used, and the cut in the middle of the rails of an 830-hole board is bridged: many boards have it.
- Wires: black for the ground and only for it, red for the main supply, orange for another supply, other colours for signals. Each wire also has a number, since a colour alone is not enough for everyone.
- Connectors are drawn from the back, where the wires are soldered, and from the front, where the plug goes. These views are mirror images: this is the most common mistake.
- More than about 15 parts: several steps, each of which can be checked before the next. The supply comes first, and is measured before anything that it can destroy is plugged in.

## Supply
A circuit without its supply cannot be built from the folder alone. What gives the current is written on the schematic, drawn on the breadboard (the USB cable of a module, the supply socket or the battery), explained in the guide, and plugged in by a numbered step, after the checks with the power off. This is also true when it seems obvious.

## Electrical rules
- **Nothing above 3.3 V on a pin of a Raspberry Pi or a Pico**, also when a cable is pulled out, a knob is at its end, or the other device is on and this one off. Put a resistor in series with what comes from outside.
- 100 nF ceramic between the supply pins of each chip, next to it.
- A supply input is protected against reverse polarity and against too much current.
- MIDI inputs go through an optocoupler. The shield of a MIDI IN socket (pin 2) stays free.
- Say, for each circuit, what is joined to the ground of the computer through USB, and what happens when two supplies are present at once.
- Block the DC between two devices with a capacitor when only the signal matters.

## Status
| Status | French | Meaning |
|---|---|---|
| `calculated` | calculé | never built |
| `built` | monté | built, not all measured |
| `validated` | validé | the measurements agree, and are in `measurements.md` |
| `rejected` | rejeté | given up; the guide says why |

Only the measurements of a person allow `built` or `validated`.

## Language
The guide, the title and the notes are in the language of the user. References are in English. The name of the folder, which the files take, is in the language of the project.
