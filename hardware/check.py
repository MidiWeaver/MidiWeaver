#!/usr/bin/env python3
"""Checks the hardware sources: the schematics, what is drawn from them, and
what the guides and the examples say about them.

It proves neither that the values are right nor that a circuit works: that
takes the datasheets, and a test on a real Pi.

Usage: hardware/kicad.sh python3 hardware/check.py [--write] [--summary <file>] [<schematic>...]

`--write` first draws the PDFs and the breadboard layouts again. `--summary`
also writes the results to a file, in Markdown.
"""

import argparse
import json
import re
import subprocess
import sys
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor
from functools import cache
from pathlib import Path

import breadboard
from breadboard import BANDS, SUPPLY, bands, file_of, merged

ROOT = Path(__file__).resolve().parent.parent
FOLDER = ROOT / "hardware"
DOCS = ROOT / "docs"
# The guides of the circuits, among others. A guide is named by its path in docs/.
GUIDES = sorted([*(DOCS / "hardware").glob("*.md"), *(DOCS / "midi").glob("*.md")])
LIBRARY = Path("/usr/share/kicad")

# The PDFs show the version of KiCad. To change it: here, in kicad.sh, then --write.
KICAD = "10.0.9"

# The guides that describe each schematic. Those for after v1 have none: their
# parts are in docs/design.md.
GUIDED = {
    "midi-din-out": ["midi/din-out.md"],
    "midi-din-in": ["midi/din-in.md"],
    "mcp3008-potentiometers": ["hardware/mcp3008.md"],
    "mcp23017-switches": ["hardware/mcp23017.md"],
    "mcp23017-encoders": ["hardware/mcp23017.md", "hardware/encoders.md"],
    "gpio-switches": ["hardware/gpio-switches.md"],
    "gpio-encoders": ["hardware/encoders.md"],
    "sustain-pedal": ["hardware/sustain-pedal.md"],
    "half-damper-pedal": ["hardware/half-damper-pedal.md"],
}
AFTER_V1 = {"cv-input", "gate-input"}

# Of several identical parts, only the first and the last are drawn. These pins
# are those of the others, or free. Any other pin left open is a mistake.
OPEN_PINS = {
    "mcp3008-potentiometers": {"U1": {2, 3, 4, 5, 6, 7}},
    "half-damper-pedal": {"U1": {2, 3, 4, 5, 6, 7, 8}},
    "mcp23017-switches": {"U2": {1, 2, 3, 4, 5, 6, 22, 23, 24, 25, 26, 27}},
    "mcp23017-encoders": {"U2": {1, 2, 3, 7, 24, 25, 26, 27}},
}

# Left out of the ERC: `parts` compares the pins and the pads instead. The
# drawings of the symbols have changed since KiCad 7, and that is no mistake.
LIBRARY_CHECKS = {"lib_symbol_mismatch", "lib_symbol_issues", "footprint_link_issues"}

# Symbols that have changed name since KiCad 7.
RENAMED = {"Interface_Expansion:MCP23017_SP": "Interface_Expansion:MCP23017x-x-SP"}

# What depends on the model has no footprint: sockets, potentiometers, switches, encoders.
NO_FOOTPRINT = {"J", "RV", "SW", "ENC"}


class Problems(list):
    def add(self, where, text):
        self.append(f"{where}: {text}")


# Reading


def tree(text):
    """The lists of a KiCad file."""
    stack = [[]]
    for quoted, mark, word in re.findall(r'("(?:[^"\\]|\\.)*")|([()])|([^\s()"]+)', text):
        if mark == "(":
            stack.append([])
        elif mark == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(quoted[1:-1] if quoted else word)
    return stack[0][0]


def inside(node, kind):
    return [child for child in node if isinstance(child, list) and child[0] == kind]


def symbol_pins(symbol):
    """The number and the name of each pin."""
    return {
        (inside(pin, "number")[0][1], plain(inside(pin, "name")[0][1]))
        for part in [symbol, *inside(symbol, "symbol")]
        for pin in inside(part, "pin")
    }


def plain(name):
    """`~{RESET}` is RESET with a bar, `V_{DD}` and `Vdd` are VDD, and `~` is no name."""
    return re.sub(r"[~_]?\{([^}]*)\}", r"\1", name).strip("~").upper()


@cache
def library(name):
    return tree((LIBRARY / "symbols" / f"{name}.kicad_sym").read_text(encoding="utf-8"))


@cache
def library_pins(name):
    """The pins of a symbol of the KiCad library, or None if it is not there."""
    folder, part = RENAMED.get(name, name).split(":")
    for symbol in inside(library(folder), "symbol"):
        if symbol[1] == part:
            parent = inside(symbol, "extends")
            return library_pins(f"{folder}:{parent[0][1]}") if parent else symbol_pins(symbol)
    return None


class Schematic:
    def __init__(self, name):
        self.name, self.file = name, file_of(name, ".kicad_sch")
        self.tree = tree(self.file.read_text(encoding="utf-8"))
        self.netlist = breadboard.netlist(name)
        self.parts = {
            part.get("ref"): (part.findtext("value") or "", part.findtext("footprint") or "")
            for part in self.netlist.iter("comp")
        }
        self.names, self.kinds, self.nets = {}, {}, {}
        for net in self.netlist.iter("net"):
            pins = set()
            for node in net.iter("node"):
                ref, number = node.get("ref"), node.get("pin")
                pin = f"{ref}.{number}"
                pins.add(pin)
                name = plain((node.get("pinfunction") or "").removesuffix(f"_{number}"))
                self.names[pin] = pin_name(self.parts[ref][0], name)
                self.kinds[pin] = node.get("pintype")
            # The supply pins of the header are the same net.
            pins = {merged(pin) for pin in pins} | pins
            for pin in pins:
                self.nets[pin] = pins

    def chips(self):
        return sorted(ref for ref in self.parts if kind(ref) == "U")

    def joined(self, a, b):
        return a == b or b in self.nets.get(a, ())

    def connected(self, pin):
        """Whether it goes to another part."""
        return any("." in other and other.split(".")[0] != pin.split(".")[0] for other in self.nets[pin])

    def header(self, name):
        """The pin of the Pi with this name, such as `GPIO17` or `SDA`."""
        return next((pin for pin, names in self.names.items() if pin[:3] == "J1." and same_name(name, names)), None)


def kind(ref):
    return ref.rstrip("0123456789")


def same_name(name, names):
    """The header symbol joins them, such as `MISO0/GPIO9`; bus 0 is implied."""
    return name in names.split("/") or f"{name}0" in names.split("/")


def pin_name(part, name):
    """The symbol of the MCP23017 calls its I2C clock SCK, the datasheet SCL."""
    return "SCL" if part.startswith("MCP23017") and name == "SCK" else name


def core(value):
    """`H11L1M (DIP-6)` is an H11L1M."""
    return value.split(" (")[0]


# 1. Electrical rules


def electrical_rules(schematic, problems):
    """The ERC of KiCad."""
    with tempfile.TemporaryDirectory() as folder:
        # A copy without its project: no setting can hide a problem.
        source, out = Path(folder) / schematic.file.name, Path(folder) / "erc.json"
        source.write_bytes(schematic.file.read_bytes())
        subprocess.run(
            ["kicad-cli", "sch", "erc", "--severity-all", "--format", "json", "-o", out, source],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        report = json.loads(out.read_text(encoding="utf-8"))
    expected = {f"{ref}.{pin}" for ref, pins in OPEN_PINS.get(schematic.name, {}).items() for pin in pins}
    found = set()
    for sheet in report["sheets"]:
        for violation in sheet["violations"]:
            if violation["type"] in LIBRARY_CHECKS:
                continue
            items = [item["description"] for item in violation["items"]]
            pin = re.match(r"Symbol (\w+) Pin (\w+) ", items[0]) if items else None
            pin = pin and f"{pin[1]}.{pin[2]}"
            if violation["type"] == "pin_not_connected":
                found.add(pin)
            if violation["type"] in ("pin_not_connected", "pin_not_driven") and pin in expected:
                continue
            problems.add(schematic.name, f"{violation['description']}: {', '.join(items)}")
    for pin in sorted(expected - found):
        problems.add(schematic.name, f"{pin} is connected: remove it from OPEN_PINS in check.py")


# 2. Parts


def parts(schematic, problems):
    """Pins as in the KiCad library, packages for a breadboard."""
    drawn = {symbol[1]: symbol_pins(symbol) for symbol in inside(inside(schematic.tree, "lib_symbols")[0], "symbol")}
    for name, pins in drawn.items():
        known = library_pins(name)
        if known is None:
            problems.add(schematic.name, f"{name} is not in the KiCad library")
        elif pins != known and name != "power:PWR_FLAG":
            problems.add(schematic.name, f"{name} has not the pins of the KiCad library: {sorted(pins ^ known)}")
    used = {}
    for symbol in inside(schematic.tree, "symbol"):
        ref = next(p[2] for p in inside(symbol, "property") if p[1] == "Reference")
        used[ref] = {number for number, _ in drawn[inside(symbol, "lib_id")[0][1]]}
    for ref, (value, footprint) in schematic.parts.items():
        if not core(value) or core(value) == "~":
            problems.add(schematic.name, f"{ref} has no value")
        if not footprint:
            if kind(ref) not in NO_FOOTPRINT:
                problems.add(schematic.name, f"{ref} has no footprint")
            continue
        folder, name = footprint.split(":")
        file = LIBRARY / "footprints" / f"{folder}.pretty" / f"{name}.kicad_mod"
        if not file.exists():
            problems.add(schematic.name, f"{ref}: {footprint} is not in the KiCad library")
            continue
        pads = re.findall(r'\(pad "([^"]*)" (\w+)', file.read_text(encoding="utf-8"))
        if {shape for _, shape in pads} != {"thru_hole"}:
            problems.add(schematic.name, f"{ref}: {footprint} is not through-hole")
        if {pad for pad, _ in pads} != used[ref]:
            problems.add(schematic.name, f"{ref}: {footprint} has not the pins of its symbol")
        if kind(ref) == "U":
            package = re.search(r"\((DIP-\d+)\)", value)
            if not package:
                problems.add(schematic.name, f"{ref}: {value!r} does not give a DIP package")
            elif not footprint.startswith(f"Package_DIP:{package[1]}_"):
                problems.add(schematic.name, f"{ref}: {value} is drawn with {footprint}")


# 3. Drawings


def export(name, out):
    with tempfile.TemporaryDirectory() as folder:
        source = Path(folder) / f"{name}.kicad_sch"
        source.write_bytes(file_of(name, ".kicad_sch").read_bytes())
        subprocess.run(["kicad-cli", "sch", "export", "pdf", "-o", out, source], check=True, stdout=subprocess.DEVNULL)


def undated(pdf):
    return re.sub(rb"/CreationDate \([^)]*\)", b"", pdf)


def drawings(schematic, write, problems):
    """The PDF, and the breadboard layout."""
    name = schematic.name
    kept = file_of(name, ".pdf")
    with tempfile.TemporaryDirectory() as folder:
        fresh = Path(folder) / kept.name
        export(name, fresh)
        if not kept.exists() or undated(kept.read_bytes()) != undated(fresh.read_bytes()):
            if write:
                kept.write_bytes(fresh.read_bytes())
            else:
                problems.add(name, "the PDF is not up to date: run check.py --write")
    board = LAYOUT.get(name)
    if not board:
        problems.add(name, "no layout in breadboard.py")
        return
    try:
        board.check(schematic.netlist)
    except SystemExit as error:
        problems.append(str(error))
        return
    drawing = board.svg()
    if not board.file.exists() or board.file.read_text(encoding="utf-8") != drawing:
        if write:
            board.file.write_text(drawing, encoding="utf-8")
        else:
            problems.add(name, "the breadboard layout is not up to date: run check.py --write")
    for ref, (value, _) in schematic.parts.items():
        if kind(ref) in NO_FOOTPRINT - {"RV"}:
            continue
        if not any(re.match(rf"{ref}: {re.escape(core(value))}(,|$)", part) for part in board.parts):
            problems.add(name, f"{ref} is not a {core(value)} on the breadboard")


def circuits():
    """The names of the schematics, which are those of their folders."""
    return {folder.name for folder in FOLDER.iterdir() if file_of(folder.name, ".kicad_sch").exists()}


def files(problems):
    """Every schematic has its folder, its other files, and its line in the README."""
    readme = (FOLDER / "README.md").read_text(encoding="utf-8")
    names = circuits()
    for name in sorted(names):
        for text in (f"[{name}]({name})", f"({name}/{name}.pdf)", f"({name}/{name}-breadboard.svg)"):
            if text not in readme:
                problems.add("hardware/README.md", f"{text} is missing")
        if not file_of(name, ".kicad_pro").exists():
            problems.add(name, "no .kicad_pro file")
        if name not in GUIDED and name not in AFTER_V1:
            problems.add(name, "no guide: add it to GUIDED in check.py")
    for end in (".kicad_sch", ".kicad_pro", ".pdf", ".svg"):
        for file in FOLDER.rglob(f"*{end}"):
            name = file.stem.removesuffix("-breadboard")
            if name not in names or file.parent != FOLDER / name:
                problems.add(file.relative_to(ROOT), "not in the folder of a schematic of that name")


# 4. Guides


def supplied(guide, text, problems):
    """A guide says when to power the Pi on, and that it supplies the circuit."""
    if not re.search(r"\]\((\.\./hardware/)?README\.md#power-on\)", text):
        problems.add(guide, "it does not say how to supply the circuit: link README.md#power-on after the wiring")


def rows(text):
    """The cells of each table: a list of columns, then of rows."""
    found = []
    for block in re.findall(r"(?:^\|.*\n)+", text, re.M):
        lines = [[cell.strip() for cell in line.strip("|\n ").split("|")] for line in block.splitlines()]
        found.append((lines[0], lines[2:]))
    return found


# The pins of a jack socket, by what the guides call them.
LUGS = {"tip": "T", "ring": "R", "sleeve": "S", "switch": "TN"}


def numbers(cell):
    """The pins of a cell: `VDD (16), VREF (15)`, `A0..A2 (15..17)`, `1, 2 and 3`, or `tip`."""
    if cell in LUGS:
        return [LUGS[cell]]
    groups = re.findall(r"\((?:pins? )?([\d. ]+)\)", cell)
    if not groups:
        groups = re.findall(r"\d+", cell) if re.fullmatch(r"[\d, and]+", cell) else []
    found = []
    for group in groups:
        first, _, last = group.partition("..")
        found += range(int(first), int(last or first) + 1)
    return found


def wiring(schematic, guide, text, problems):
    """The tables that give the connections, pin by pin."""
    columns = {core(schematic.parts[ref][0]).split("-")[0]: ref for ref in schematic.chips()}
    columns |= {name.removesuffix("M"): ref for name, ref in columns.items()}
    socket = next((ref for ref in schematic.parts if kind(ref) == "J" and ref != "J1"), None)
    columns |= {"DIN socket": socket, "Jack socket": socket}
    columns["Pi 3, 3+, 4 and 5"] = "J1"
    written, supplies, tables = set(), set(), 0
    for heads, lines in rows(text):
        if columns.get(heads[0]) is None or columns.get(heads[-1]) is None:
            continue
        tables += 1
        left, right = columns[heads[0]], columns[heads[-1]]
        for line in lines:
            where = f"{guide}: {' | '.join(line)}"
            pins = [f"{left}.{number}" for number in numbers(line[0])]
            ends = [f"{right}.{number}" for number in numbers(line[-1])]
            written |= {*pins, *ends}
            supplies |= {int(end[3:]) for end in ends if end[:3] == "J1." and int(end[3:]) in SUPPLY}
            if not pins or not (ends or line[-1] == "not connected"):
                problems.append(f"{where}: no pin numbers")
                continue
            through = line[1] if len(line) == 3 else "–"
            for pin in pins:
                if not ends:
                    if schematic.connected(pin):
                        problems.append(f"{where}: {pin} is connected in {schematic.name}")
                elif through == "–":
                    if not all(schematic.joined(pin, end) for end in ends):
                        problems.append(f"{where}: not connected in {schematic.name}")
                elif not any(
                    core(value).split(",")[0] == through
                    and any(
                        schematic.joined(f"{ref}.{a}", pin) and schematic.joined(f"{ref}.{b}", ends[0])
                        for a, b in ("12", "21")
                    )
                    for ref, (value, _) in schematic.parts.items()
                ):
                    problems.append(f"{where}: no such part between them in {schematic.name}")
    if not tables:
        return
    for pin in sorted(schematic.names):
        ref, number = pin.split(".")
        if ref not in columns.values() or (ref == "J1" and int(number) in SUPPLY) or pin in written:
            continue
        if any(o[:3] == "J1." and o != pin for o in schematic.nets[pin]) or (ref == "J1" and schematic.connected(pin)):
            problems.add(guide, f"{pin}, connected in {schematic.name}, is in no table")
    drawn = {int(end[3:]) for wire in LAYOUT[schematic.name].wires for end in wire[:2] if end[:3] == "J1."}
    if supplies != drawn & set(SUPPLY):
        problems.add(guide, f"supply pins {sorted(supplies)}, but {sorted(drawn & set(SUPPLY))} on the breadboard")


def encoder_rows(schematic, text):
    """The pins of A, B and the button of each encoder, for this schematic."""
    chip = (schematic.chips() or ["J1"])[0]
    for heads, lines in rows(text):
        if heads == ["Encoder", "A", "B", "Button"] and lines[0][1].startswith("GPIO") == (chip == "J1"):
            return {int(line[0]): [(cell.split(" ")[0], f"{chip}.{numbers(cell)[0]}") for cell in line[1:]]
                    for line in lines}  # fmt: skip
    return {}


def free_pins(text):
    """The pins of the Pi for switches, such as `5 (29)`."""
    for heads, lines in rows(text):
        if heads[0] == "GPIO":
            return {f"GPIO{gpio}": f"J1.{pin}" for line in lines for gpio, pin in re.findall(r"(\d+) \((\d+)\)", line[0])}
    return {}


def repeated(schematic, texts, problems):
    """The first and the last of the identical parts, on the pins of the guide."""
    if any(kind(ref) == "ENC" for ref in schematic.parts):
        table = encoder_rows(schematic, texts["hardware/encoders.md"])
        for number in (1, max(table, default=1)):
            wanted = [pin for _, pin in table.get(number, [])]
            if not wanted or not all(
                schematic.joined(f"ENC{number}.{leg}", pin) for leg, pin in zip(("A", "B", "S1"), wanted)
            ):
                problems.add("hardware/encoders.md", f"encoder {number} is not wired like this in {schematic.name}")
        others = {pin for number, cells in table.items() if f"ENC{number}" not in schematic.parts for _, pin in cells}
        if any(schematic.connected(pin) for pin in others):
            problems.add("hardware/encoders.md", f"a pin of an encoder that is not drawn is used in {schematic.name}")
    if schematic.name == "gpio-switches":
        free = free_pins(texts["hardware/gpio-switches.md"])
        switches = {ref for ref in schematic.parts if kind(ref) == "SW"}
        if switches != {"SW1", f"SW{len(free)}"}:
            problems.add("hardware/gpio-switches.md", f"{len(free)} free pins, but the schematic has {sorted(switches)}")
        for ref in sorted(switches):
            if not any(schematic.joined(f"{ref}.1", pin) for pin in free.values()):
                problems.add("hardware/gpio-switches.md", f"{ref} is not on a free pin in {schematic.name}")


PIN = re.compile(r"\b([A-Z][A-Z0-9]*|3\.3 V|5 V)(?:\.\.([A-Z]+\d+))? \((?:pins? )?(\d+)(?:\.\.(\d+))?\)")


def pin_names(where, text, schematics, problems):
    """Everywhere in a guide, `GPIO17 (11)`: the name and the number of a pin."""
    known = {}
    for schematic in schematics:
        for pin, names in schematic.names.items():
            ref, number = pin.split(".")
            if ref == "J1" or kind(ref) == "U":
                for name in {SUPPLY.get(int(number))} if ref == "J1" and int(number) in SUPPLY else names.split("/"):
                    known.setdefault(name, set()).add(int(number))
                    known.setdefault(name.removesuffix("0") if name[:2] != "GP" else name, set()).add(int(number))
    for match in PIN.finditer(text):
        for name, number in ((match[1], match[3]), (match[2], match[4])):
            if name and int(number) not in known.get(name, ()):
                problems.add(where, f"{match[0]}: {name} is on {sorted(known.get(name, ())) or 'no pin'}")


WORDS = {"R": "resistor", "C": "capacitor", "D": "diode", "U": "", "RV": "potentiometers", "SW": "switches",
         "ENC": "encoders", "J": "socket"}  # fmt: skip


def parts_list(schematics, names, texts, problems):
    """The parts of the guides are those of the schematics, in the same number."""
    needed = {}
    for schematic in schematics:
        for ref, (value, _) in schematic.parts.items():
            if ref != "J1":
                needed.setdefault((kind(ref), core(value) if kind(ref) in "RCDURV" else ""), set()).add(ref)
    section = "\n".join(re.search(r"^## Parts\n(.*?)^## ", texts[name], re.M | re.S)[1] for name in names)
    lines = [line for line in section.splitlines() if line.startswith("- ")]
    where, listed = " and ".join(names), 0
    for (letter, value), refs in needed.items():
        line = next((line for line in lines if value in line and WORDS[letter].lower() in line.lower()), None)
        if not line:
            problems.add(where, f"{', '.join(sorted(refs))}: no {value or WORDS[letter]} in the parts")
            continue
        last = max(int(ref[len(letter) :]) for ref in refs)
        count = re.match(r"- (?:1 to )?(\d+) ", line)
        wanted = last if letter in ("RV", "SW") else len(refs)
        if letter != "ENC":
            listed += 1
            if not count or int(count[1]) != wanted:
                problems.add(where, f"{wanted} needed for {', '.join(sorted(refs))}: {line}")
    counted = [line for line in lines if re.match(r"- \d", line)]
    if len(counted) > listed:
        problems.add(where, f"{len(counted)} parts in the list, {listed} in the schematics")


def packages(schematics, problems):
    """The table of the DIP references."""
    text = (DOCS / "hardware" / "README.md").read_text(encoding="utf-8")
    known = dict(re.findall(r"^\| \w+ \| `([^`]+)`, (DIP-\d+) \|", text, re.M))
    for schematic in schematics:
        for ref in schematic.chips():
            value = schematic.parts[ref][0]
            if schematic.name in GUIDED and f"({known.get(core(value))})" not in value:
                problems.add("docs/hardware/README.md", f"{value} is not in the table of the chips")


def five_bands(value):
    """The bands of a 1 % resistor: three digits, the zeros, then brown."""
    first, second, zeros, _ = bands(value)
    colors = list(BANDS)
    zeros = colors.index(zeros) - 1
    return [first, second, "black", colors[zeros] if zeros >= 0 else "gold", "brown"]


def colours(problems):
    for file in [*GUIDES, DOCS / "design.md"]:
        text = file.read_text(encoding="utf-8")
        where = file.relative_to(ROOT)
        for value, names in re.findall(r"(\d+ k?Ω)(?:, [\d.]+ W)? \(\[([a-z, ]+)\]\((?:\.\./hardware/)?README\.md#resistor-colours\)\)", text):
            if names.split(", ") != bands(value):
                problems.add(where, f"{value} is {', '.join(bands(value))}, not {names}")
        for heads, lines in rows(text):
            if heads[0] == "Value":
                for value, four, five in lines:
                    if four.split(", ") != bands(value) or five.split(", ") != five_bands(value):
                        problems.add(where, f"wrong colours for {value}")


def design(schematics, problems):
    """The parts of the circuits for after v1."""
    text = (DOCS / "design.md").read_text(encoding="utf-8")
    lines = next(lines for heads, lines in rows(text) if heads[:2] == ["Part", "Reference"])
    listed = {ref: line for line in lines for ref in line[0].split(", ")}
    for schematic in schematics:
        if schematic.name not in AFTER_V1:
            continue
        for ref, (value, _) in schematic.parts.items():
            line = listed.get(ref, ["", "", ""])
            if ref != "J1" and kind(ref) != "J" and not re.match(rf"{re.escape(core(value))}(,|$)", line[1]):
                problems.add("docs/design.md", f"{ref} is a {value} in {schematic.name}")
            if kind(ref) == "R" and line[2].split(", ") != bands(value):
                problems.add("docs/design.md", f"{ref}, {value}: {', '.join(bands(value))}")
    pin_names("docs/design.md", text, schematics, problems)


# 5. Rules of the project


def rules(schematic, problems):
    """No 5 V, and a capacitor next to each chip."""
    if schematic.connected("J1.2") or schematic.connected("J1.4"):
        problems.add(schematic.name, "5 V of the Pi is used")
    capacitors = [
        ref for ref, (value, _) in schematic.parts.items()
        if value == "100 nF" and any(
            schematic.joined(f"{ref}.{a}", "3.3 V") and schematic.joined(f"{ref}.{b}", "GND") for a, b in ("12", "21")
        )
    ]  # fmt: skip
    if len(capacitors) < len(schematic.chips()):
        problems.add(schematic.name, "a chip has no 100 nF capacitor between 3.3 V and ground")
    for pin, pin_kind in schematic.kinds.items():
        if kind(pin.split(".")[0]) == "U" and pin_kind.startswith("power_in"):
            if not (schematic.joined(pin, "3.3 V") or schematic.joined(pin, "GND")):
                problems.add(schematic.name, f"{pin} is a supply pin, on neither 3.3 V nor ground")


def configurations():
    """The hardware of each example and of each guide."""
    for file in sorted((ROOT / "examples").glob("*/hardware.toml")):
        yield file.relative_to(ROOT), file.read_text(encoding="utf-8")
    for file in GUIDES:
        for block in re.findall(r"^```toml\n(.*?)^```", file.read_text(encoding="utf-8"), re.M | re.S):
            yield file.relative_to(ROOT), block


def configured(schematics, texts, problems):
    """The pins and the buses of the configurations are those of the schematics."""
    known = {schematic.name: schematic for schematic in schematics}
    for where, text in configurations():
        for direction, tables in tomllib.loads(text).items():
            if direction not in ("inputs", "outputs"):
                continue
            for name, table in tables.items():
                if isinstance(table, dict):
                    for problem in component(known, texts, direction, table):
                        problems.add(where, f"{direction}.{name}: {problem}")


def component(known, texts, direction, table):
    chip, sort = table.get("chip"), table.get("type")
    if sort == "midi_din" and "port" not in table:
        schematic, pin = (known["midi-din-in"], "RXD") if direction == "inputs" else (known["midi-din-out"], "TXD")
        if not schematic.connected(schematic.header(pin)):
            yield f"{pin} is not used in {schematic.name}"
    elif chip == "mcp3008":
        schematic = known["mcp3008-potentiometers"]
        bus, _, select = table["bus"].removeprefix("spi").partition(".")
        used = schematic.header("CE0")
        if bus != "0" or (select == "0") != schematic.joined(used, chip_pin(schematic, "CS")):
            yield f"{table['bus']} is not the bus of {schematic.name}"
        if not usable(schematic, chip_pin(schematic, f"CH{table['channel']}")):
            yield f"channel {table['channel']} is not used in {schematic.name}"
    elif chip == "mcp23017":
        encoder = sort == "encoder"
        schematic = known["mcp23017-encoders" if encoder else "mcp23017-switches"]
        for line in ("SDA", "SCL"):
            if table["bus"] != "i2c-1" or not schematic.joined(schematic.header(line), chip_pin(schematic, line)):
                yield f"{line} of {table['bus']} is not wired like this in {schematic.name}"
        address = 0x20 + sum(2**i for i in range(3) if schematic.joined(chip_pin(schematic, f"A{i}"), "3.3 V"))
        if table.get("address", 0x20) != address:
            yield f"the address of {schematic.name} is {address:#x}"
        if "interrupt" in table:
            pin = schematic.header(table["interrupt"])
            if not pin or not schematic.joined(pin, chip_pin(schematic, "INTA")):
                yield f"INTA does not go to {table['interrupt']} in {schematic.name}"
        if encoder:
            yield from pair(schematic, texts, table["pins"])
        elif not usable(schematic, chip_pin(schematic, table["pin"])):
            yield f"{table['pin']} is not used in {schematic.name}"
    elif sort == "encoder" and "pins" in table:
        yield from pair(known["gpio-encoders"], texts, table["pins"])
    elif sort == "switch" and "pin" in table:
        if table["pin"] not in free_pins(texts["hardware/gpio-switches.md"]):
            yield f"{table['pin']} is not a free pin of the guide"
    elif chip or sort in ("adc", "encoder", "switch"):
        yield "check.py does not know this component"


def chip_pin(schematic, name):
    """The pin of the chip with this name."""
    ref = schematic.chips()[0]
    return next((p for p, names in schematic.names.items() if p.startswith(f"{ref}.") and same_name(name, names)), None)


def usable(schematic, pin):
    """Drawn, or for a part that is not drawn."""
    if pin is None:
        return False
    ref, number = pin.split(".")
    return schematic.connected(pin) or int(number) in OPEN_PINS[schematic.name][ref]


def pair(schematic, texts, pins):
    if pins not in [[name for name, _ in cells[:2]] for cells in encoder_rows(schematic, texts["hardware/encoders.md"]).values()]:
        yield f"{pins} are not the pins of an encoder of the guide"


# All of it

LAYOUT = {}

# What the summary shows of each schematic, in this order, and then of the rest.
OF_EACH = ("Electrical rules", "Parts", "Drawings", "Guide", "Rules")
OF_ALL = ("Files", "Guides", "Examples")


def summary(found, names):
    """A table in Markdown, then the problems."""
    sign = lambda key: "❌ " + str(len(found[key])) if found.get(key) else "✅" if key in found else "–"  # noqa: E731
    lines = [f"| Schematic | {' | '.join(OF_EACH)} |", "|---" * (len(OF_EACH) + 1) + "|"]
    lines += [f"| {name} | {' | '.join(sign((step, name)) for step in OF_EACH)} |" for name in names]
    lines += ["", f"| {' | '.join(OF_ALL)} |", "|---" * len(OF_ALL) + "|"]
    lines += [f"| {' | '.join(sign((step, None)) for step in OF_ALL)} |", ""]
    # As code, on one line: what comes from a file is shown as it is.
    listed = dict.fromkeys(problem for some in found.values() for problem in some)
    return "\n".join(lines + [f"- `{' '.join(problem.replace('`', chr(39)).split())}`" for problem in listed]) + "\n"


def main():
    options = argparse.ArgumentParser(description="Checks the hardware sources.")
    options.add_argument("names", nargs="*", metavar="schematic", help="all of them by default")
    options.add_argument("--write", action="store_true", help="first draw the PDFs and the layouts again")
    options.add_argument("--summary", type=Path, metavar="FILE", help="also write the results there, in Markdown")
    options = options.parse_args()
    version = subprocess.run(["kicad-cli", "version"], check=True, capture_output=True, text=True).stdout.strip()
    if version != KICAD:
        sys.exit(f"KiCad {KICAD} is needed, not {version}: run it with hardware/kicad.sh")
    for layout in breadboard.LAYOUTS:
        board = layout()
        LAYOUT[board.name] = board
    every = sorted(circuits())
    if unknown := set(options.names) - set(every):
        sys.exit(f"no schematic named {', '.join(sorted(unknown))}")

    # The problems of each step, for each schematic or for all of them (None).
    found = {}
    step = lambda name, schematic=None: found.setdefault((name, schematic and schematic.name), Problems())  # noqa: E731
    with ThreadPoolExecutor() as pool:
        schematics = list(pool.map(Schematic, every))
        chosen = [schematic for schematic in schematics if schematic.name in (options.names or every)]
        list(pool.map(electrical_rules, chosen, [step("Electrical rules", schematic) for schematic in chosen]))
        lists = [step("Drawings", schematic) for schematic in chosen]
        list(pool.map(drawings, chosen, [options.write] * len(chosen), lists))
    for schematic in chosen:
        parts(schematic, step("Parts", schematic))
        rules(schematic, step("Rules", schematic))

    texts = {file.relative_to(DOCS).as_posix(): file.read_text(encoding="utf-8") for file in GUIDES}
    for schematic in schematics:
        for guide in GUIDED.get(schematic.name, []):
            wiring(schematic, guide, texts[guide], step("Guide", schematic))
        if schematic.name in GUIDED:
            repeated(schematic, texts, step("Guide", schematic))
    files(step("Files"))
    for guide in sorted({guide for guides in GUIDED.values() for guide in guides}):
        supplied(guide, texts[guide], step("Guides"))
    for guide, text in texts.items():
        about = [schematic for schematic in schematics if guide in GUIDED.get(schematic.name, [])]
        pin_names(guide, text, about or schematics, step("Guides"))
    # Two guides that share a schematic share its parts: they are read together.
    groups = {frozenset(guides) for guides in GUIDED.values()}
    for guides in (group for group in groups if not any(group < other for other in groups)):
        about = [schematic for schematic in schematics if guides.issuperset(GUIDED.get(schematic.name, ["none"]))]
        parts_list(about, sorted(guides), texts, step("Guides"))
    packages(schematics, step("Guides"))
    colours(step("Guides"))
    design(schematics, step("Guides"))
    configured(schematics, texts, step("Examples"))

    if options.summary:
        options.summary.write_text(summary(found, every), encoding="utf-8")
    problems = list(dict.fromkeys(problem for some in found.values() for problem in some))
    print(*problems, sep="\n", end="\n" if problems else "")
    if problems:
        sys.exit(f"{len(problems)} problems")
    print(f"{len(chosen)} schematics, their drawings, guides and examples: no problem found")


if __name__ == "__main__":
    main()
