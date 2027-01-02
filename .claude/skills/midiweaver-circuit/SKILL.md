---
name: midiweaver-circuit
description: Adds or changes a circuit of MidiWeaver in hardware/ - KiCad schematic, PDF, breadboard layout - with its connection guide in docs/hardware/ and the checks. Use it for any work on a file of hardware/ or docs/hardware/, when a new sensor, socket, chip or control must be wired to the Raspberry Pi, and to bring in a circuit that was first tried elsewhere.
---

# A circuit of MidiWeaver

Read [conventions.md](conventions.md) first: the rules for the parts, the drawings, the supply and the status. It is the same file, word for word, as in the skill `electronics-circuit`, which makes experiments in a conversation, outside this repository. A rule changed in one is changed in the other. What only concerns MidiWeaver is below, and comes first if they differ.

Experiments do not go in this repository. A circuit enters it when MidiWeaver supports it, with its guide, or when `docs/design.md` describes it for later.

## The files

| | |
|---|---|
| `hardware/<name>/<name>.kicad_sch`, `.kicad_pro` | the schematic: the reference for the parts and the connections |
| `hardware/<name>/<name>.pdf`, `<name>-breadboard.svg` | made by `check.py --write`: never change them by hand |
| `hardware/breadboard.py` | the layouts: one function per circuit, listed in `LAYOUTS` |
| `hardware/check.py` | the checks; `GUIDED` gives the guides of each circuit, `OPEN_PINS` the pins left open |
| `docs/hardware/<guide>.md` | the connection guide. Those of the DIN sockets are in `docs/midi/`, with the other MIDI connections |

## What differs from the conventions
- **The Raspberry Pi is the centre.** `J1` is its 40-pin header, in every schematic. It supplies the circuit with 3.3 V; its 5 V pins are never used. The Pi 3, 3+, 4 and 5 are all covered.
- **The references continue from one schematic to the next** for chips, resistors, capacitors, diodes and sockets, so that two circuits can share a breadboard. `J1`, and a chip used by several circuits with its capacitor, keep theirs. Switches, potentiometers and encoders start at 1.
- **The title block** holds `MidiWeaver: <title>`, and nothing else.
- **Of several identical parts, draw the first and the last,** with a note between them, and list the pins of the others in `OPEN_PINS`.
- **A chip gives its package in its value:** `H11L1M (DIP-6)`. Add it to the table of `docs/hardware/README.md`. Resistors: `220 Ω, 0.25 W` if the power matters.
- **The list of parts is in the guide,** with the colours of the resistors. There is no CSV file. The guide names the parts by their value, not by their reference.
- **The wires have no number** in the drawings: both ends are written in the list.
- **The status is at the top of the guide:** "Not yet tried on a real Pi", until the maintainer has tried it. Neither the drawings nor the guide may say that it works before.
- **Everything is in English,** the names of the folders too. The licence is CERN-OHL-S-2.0 (`hardware/LICENSE`): do not copy a drawing from elsewhere.

## Steps
1. Start from the latest `main`, on a new branch.
2. Calculate the values, with the worst cases, and check the pins against the datasheets. Say which ones you could not read.
3. Make `hardware/<name>/<name>.kicad_sch`, in the format of KiCad 7 (`version 20230121`), and a `.kicad_pro` that holds `{}`. Start from the closest circuit.
4. Write its layout in `hardware/breadboard.py`, and add the function to `LAYOUTS`.
5. Write the guide, with these titles: Parts, Wiring, Configuration, Check, and Good to know if needed. After the wiring, link `README.md#power-on`, which says how to supply the circuit. Add the guide to `GUIDED`, to `docs/README.md` and to the table of `docs/hardware/README.md`.
6. Add the circuit to the table of `hardware/README.md`.
7. Draw, then check, until there is no problem left (Docker is needed):

   ```sh
   hardware/kicad.sh python3 hardware/check.py --write
   hardware/kicad.sh python3 hardware/test_check.py
   cargo test -p midiweaver-core --test docs
   python3 site/build.py
   ```

8. **Look at the PDF and at the SVG**, as images: the checks do not see a text over another, or a wire that hides a part.
9. Read the guide as somebody who has the parts on the table and nothing plugged in. Every action must be there, in order.

A difference between the schematic and the breadboard is a mistake in one of them. Find which one by thinking about the circuit, not by changing the one that is easier to change.

If you add a check to `check.py`, add a mistake that it must see to `test_check.py`.

## Bring in a circuit tried elsewhere
The folder made by `electronics-circuit` has more files than needed here. Take `<name>.kicad_sch` and `<name>.kicad_pro`, then:

- change the references, the values of the chips and the texts as above, and those of the title block;
- write the layout again in `hardware/breadboard.py`, from its `layout.py`: the functions are not the same;
- write the guide again with the titles above, and keep the calculations that explain a value;
- keep the measurements, if somebody made some: say in the pull request who measured what, and on which Pi.
