#!/usr/bin/env python3
"""Makes one mistake at a time in a copy of the sources: check.py must see it.

Usage: hardware/kicad.sh python3 hardware/test_check.py
"""

import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The schematic to check, the file, what to replace, by what, and what check.py must say.
MISTAKES = {
    # Electrical rules
    "a wire is missing": (
        "midi-din-in", "hardware/midi-din-in/midi-din-in.kicad_sch",
        "(wire (pts (xy 134.62 96.52) (xy 153.67 96.52))", "(wire (pts (xy 140 96.52) (xy 153.67 96.52))",
        "midi-din-in: Pin not connected: Symbol U3 Pin 1",
    ),
    "a supply symbol is missing": (
        "midi-din-out", "hardware/midi-din-out/midi-din-out.kicad_sch",
        '(symbol (lib_id "power:PWR_FLAG") (at 63.5 152.4 90)', '(symbol (lib_id "power:PWR_FLAG") (at 20 20 90)',
        "not driven by any Output Power pins",
    ),
    "a pin that is open on purpose is connected": (
        "mcp3008-potentiometers", "hardware/check.py",
        '{"U1": {2,', '{"U1": {1, 2,',
        "U1.1 is connected: remove it from OPEN_PINS",
    ),
    # Parts
    "a surface-mount footprint": (
        "midi-din-out", "hardware/midi-din-out/midi-din-out.kicad_sch",
        "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal", "Resistor_SMD:R_0805_2012Metric",
        "R_0805_2012Metric is not through-hole",
    ),
    "a footprint with other pins": (
        "midi-din-in", "hardware/midi-din-in/midi-din-in.kicad_sch",
        "DIP-6_W7.62mm", "DIP-8_W7.62mm",
        "U3: Package_DIP:DIP-8_W7.62mm has not the pins of its symbol",
    ),
    "a footprint that does not exist": (
        "midi-din-in", "hardware/midi-din-in/midi-din-in.kicad_sch",
        "DIP-6_W7.62mm", "DIP-6_W7.63mm",
        "DIP-6_W7.63mm is not in the KiCad library",
    ),
    "two pins of a symbol exchanged": (
        "mcp3008-potentiometers", "hardware/mcp3008-potentiometers/mcp3008-potentiometers.kicad_sch",
        '(name "CH3"', '(name "CH4"',
        "Analog_ADC:MCP3008 has not the pins of the KiCad library",
    ),
    "a chip without its package": (
        "midi-din-in", "hardware/midi-din-in/midi-din-in.kicad_sch",
        "H11L1M (DIP-6)", "H11L1M",
        "does not give a DIP package",
    ),
    # Drawings
    "a PDF of another drawing": (
        "midi-din-out", "hardware/midi-din-out/midi-din-out.kicad_sch",
        "MIDI output on GPIO14 (pin 8)", "MIDI output on GPIO14, pin 8",
        "midi-din-out: the PDF is not up to date",
    ),
    "another wire on the breadboard": (
        "midi-din-out", "hardware/breadboard.py",
        'b.wire("J1.8", "e20"', 'b.wire("J1.10", "e20"',
        "midi-din-out: not the connections of the schematic",
    ),
    "a layout that was not drawn again": (
        "midi-din-out", "hardware/breadboard.py",
        'Board("midi-din-out", "MIDI DIN output"', 'Board("midi-din-out", "DIN output"',
        "midi-din-out: the breadboard layout is not up to date",
    ),
    "a wire in a hole that the rails do not have": (
        "midi-din-in", "hardware/breadboard.py",
        'b.wire("j20", "T+20", RED)', 'b.wire("j20", "T+18", RED)',
        "T+18: the rails have no hole there, use T+17 or T+19",
    ),
    "another resistor on the breadboard": (
        "midi-din-out", "hardware/breadboard.py",
        '"R1", "33 Ω, 0.5 W"', '"R1", "330 Ω, 0.5 W"',
        "R1 is not a 33 Ω, 0.5 W on the breadboard",
    ),
    # Guides
    "a wrong pin in a table": (
        "midi-din-in", "docs/hardware/midi-din-in.md",
        "| 4 | GPIO15, RXD (10) |", "| 4 | GPIO14, TXD (8) |",
        "4 | GPIO14, TXD (8): not connected in midi-din-in",
    ),
    "the lugs of a socket exchanged": (
        "half-damper-pedal", "docs/hardware/half-damper-pedal.md",
        "| ring | 1 kΩ | CH0 (1) |", "| tip | 1 kΩ | CH0 (1) |",
        "tip | 1 kΩ | CH0 (1): no such part between them in half-damper-pedal",
    ),
    "a lug that is wired elsewhere in the schematic": (
        "sustain-pedal", "docs/hardware/sustain-pedal.md",
        "| switch | – | GND (6) |", "| switch | – | 3.3 V (1) |",
        "switch | – | 3.3 V (1): not connected in sustain-pedal",
    ),
    "a wrong part in a table": (
        "midi-din-out", "docs/hardware/midi-din-out.md",
        "| 5 | 10 Ω | GPIO14, TXD (8) |", "| 5 | 33 Ω | GPIO14, TXD (8) |",
        "no such part between them in midi-din-out",
    ),
    "a connection that no table gives": (
        "mcp23017-switches", "docs/hardware/mcp23017.md",
        "| INTA (20) | GPIO17 (11) |\n", "",
        "U2.20, connected in mcp23017-switches, is in no table",
    ),
    "another ground pin than on the breadboard": (
        "mcp3008-potentiometers", "docs/hardware/mcp3008.md",
        "| GND (6) |", "| GND (9) |",
        "supply pins [1, 9], but [1, 6] on the breadboard",
    ),
    "a pin number that is not that of the name": (
        "gpio-switches", "docs/hardware/encoders.md",
        "GPIO23 (16)", "GPIO23 (18)",
        "GPIO23 (18): GPIO23 is on [16]",
    ),
    "the pins of a drawn encoder exchanged": (
        "gpio-encoders", "docs/hardware/encoders.md",
        "| 5 | GPIO26 (37) | GPIO20 (38) |", "| 5 | GPIO20 (38) | GPIO26 (37) |",
        "encoder 5 is not wired like this in gpio-encoders",
    ),
    "a resistor of another value in the parts": (
        "midi-din-in", "docs/hardware/midi-din-in.md",
        "- 1 resistor, 470 Ω, 0.25 W ([yellow, violet, brown, gold]", "- 1 resistor, 47 Ω, 0.25 W ([yellow, violet, black, gold]",
        "R4: no 470 Ω, 0.25 W in the parts",
    ),
    "a part that no schematic has": (
        "midi-din-in", "docs/hardware/midi-din-in.md",
        "- 1 capacitor, 100 nF\n", "- 1 capacitor, 100 nF\n- 1 capacitor, 10 nF\n",
        "midi-din-in.md: 7 parts in the list, 6 in the schematics",
    ),
    "the colours of another resistor": (
        "midi-din-out", "docs/hardware/midi-din-out.md",
        "[orange, orange, black, gold]", "[orange, orange, brown, gold]",
        "33 Ω is orange, orange, black, gold",
    ),
    "wrong colours in the table of the resistors": (
        "midi-din-out", "docs/hardware/README.md",
        "red, red, black, black, brown", "red, red, brown, black, brown",
        "wrong colours for 220 Ω",
    ),
    "wrong colours for a circuit of after v1": (
        "cv-input", "docs/design.md",
        "brown, grey, yellow, gold", "brown, grey, orange, gold",
        "R6, 180 kΩ: brown, grey, yellow, gold",
    ),
    "the surface-mount reference of a chip": (
        "midi-din-in", "docs/hardware/README.md",
        "`H11L1M`, DIP-6", "`H11L1SM`, DIP-6",
        "H11L1M (DIP-6) is not in the table of the chips",
    ),
    "a guide that does not say how to supply the circuit": (
        "gpio-switches", "docs/hardware/gpio-switches.md",
        "](README.md#power-on)", "](README.md)",
        "gpio-switches.md: it does not say how to supply the circuit",
    ),
    # Files
    "a circuit that the list does not link": (
        "midi-din-in", "hardware/README.md",
        "(midi-din-in/midi-din-in.pdf)", "(midi-din-in.pdf)",
        "(midi-din-in/midi-din-in.pdf) is missing",
    ),
    # Rules
    "5 V instead of 3.3 V": (
        "midi-din-out", "hardware/midi-din-out/midi-din-out.kicad_sch",
        "(wire (pts (xy 68.58 73.66) (xy 68.58 58.42))", "(wire (pts (xy 58.42 73.66) (xy 68.58 58.42))",
        "midi-din-out: 5 V of the Pi is used",
    ),
    "no capacitor for a chip": (
        "midi-din-in", "hardware/midi-din-in/midi-din-in.kicad_sch",
        '"100 nF"', '"10 nF"',
        "a chip has no 100 nF capacitor",
    ),
    "another address in an example": (
        "mcp23017-switches", "examples/02-gpio/hardware.toml",
        "address = 0x20", "address = 0x21",
        "inputs.button: the address of mcp23017-switches is 0x20",
    ),
    "another interrupt in an example": (
        "mcp23017-switches", "examples/02-gpio/hardware.toml",
        '"GPIO17"', '"GPIO27"',
        "INTA does not go to GPIO27",
    ),
    "a pin that must stay free in an example": (
        "mcp23017-switches", "examples/02-gpio/hardware.toml",
        '"GPA0"', '"GPA7"',
        "GPA7 is not used in mcp23017-switches",
    ),
    "another bus in a guide": (
        "mcp3008-potentiometers", "docs/hardware/mcp3008.md",
        'bus = "spi0.0"', 'bus = "spi0.1"',
        "spi0.1 is not the bus of mcp3008-potentiometers",
    ),
    "the pins of two encoders in an example": (
        "gpio-encoders", "examples/14-wired-encoder/hardware.toml",
        '["GPIO5", "GPIO6"]', '["GPIO5", "GPIO4"]',
        "['GPIO5', 'GPIO4'] are not the pins of an encoder of the guide",
    ),
}  # fmt: skip


def attempt(mistake):
    schematic, file, old, new, expected = mistake
    with tempfile.TemporaryDirectory() as folder:
        for part in ("hardware", "docs", "examples"):
            shutil.copytree(ROOT / part, Path(folder) / part, ignore=shutil.ignore_patterns("__pycache__"))
        target = Path(folder) / file
        text = target.read_text(encoding="utf-8")
        if old not in text:
            return f"{old!r} is no longer in {file}"
        target.write_text(text.replace(old, new), encoding="utf-8")
        run = subprocess.run(
            [sys.executable, "-B", Path(folder) / "hardware" / "check.py", schematic], capture_output=True, text=True
        )
        said = run.stdout + run.stderr
        if run.returncode == 0:
            return "not seen"
        if expected not in said or "Traceback" in said:
            return f"{expected!r} expected, not:\n{said}"
    return None


if __name__ == "__main__":
    with ThreadPoolExecutor(4) as pool:
        results = list(zip(MISTAKES, pool.map(attempt, MISTAKES.values())))
    failed = [f"{name}: {result}" for name, result in results if result]
    print("\n".join(failed))
    if failed:
        sys.exit(f"{len(failed)} of {len(results)} mistakes not reported as expected")
    print(f"{len(results)} mistakes, all seen")
