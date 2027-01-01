#!/usr/bin/env python3
"""Draws the breadboard layouts, one SVG next to each schematic.

Before writing a drawing, it compares its connections with those of the KiCad
schematic of the same name, and stops if they differ or if a hole is used twice.
check.py does it for all of them, and checks the rest.

Usage: python3 hardware/breadboard.py    (needs kicad-cli)
"""

import math
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ElementTree
from html import escape
from pathlib import Path

FOLDER = Path(__file__).parent


def file_of(name, end):
    """Each circuit has its folder: `hardware/midi-din-in/midi-din-in.pdf`."""
    return FOLDER / name / f"{name}{end}"


# Drawing units: a hole every 20.
STEP = 20
COLUMNS = 30
LEFT = 40
HEADER = {"x": 60, "step": 28, "even": 150, "odd": 178}
ROWS = {"T+": 280, "T-": 300}
ROWS |= {row: 340 + 20 * i for i, row in enumerate("jihgf")}
ROWS |= {row: 480 + 20 * i for i, row in enumerate("edcba")}
ROWS |= {"B+": 600, "B-": 620}
BOTTOM = 720
PANEL = 690
WIDTH = 1080

SUPPLY = {1: "3.3 V", 17: "3.3 V", 2: "5 V", 4: "5 V"}
SUPPLY |= {pin: "GND" for pin in (6, 9, 14, 20, 25, 30, 34, 39)}
RED, BLACK = "#d62828", "#222222"
BLUE, GREEN, ORANGE, PURPLE, TEAL, BROWN = (
    "#1f6fd6", "#2e9e44", "#e8820c", "#8a3ffc", "#0d9aa5", "#8d5a2b",
)  # fmt: skip

# The colour code of resistors: the digits 0 to 9, then gold.
BANDS = {
    "black": "#111111", "brown": "#7b4a21", "red": "#d62828", "orange": "#f07f13", "yellow": "#f4d11f",
    "green": "#2e9e44", "blue": "#1f6fd6", "violet": "#8a3ffc", "grey": "#8b9096", "white": "#ffffff",
    "gold": "#b8901c",
}  # fmt: skip


def bands(label):
    """The four bands of a 5 % resistor, from a label such as `220 Ω, 0.25 W`."""
    number, unit = label.split(",")[0].split()
    ohms = int(number) * {"Ω": 1, "kΩ": 1000}[unit]
    digits = str(ohms)
    if ohms < 10 or digits[2:].strip("0"):
        sys.exit(f"{label}: not a value of two digits and zeros")
    colors = list(BANDS)
    return [colors[int(digits[0])], colors[int(digits[1])], colors[len(digits) - 2], "gold"]


def column(col):
    return LEFT + STEP * col


def in_rail(col):
    """A rail has five groups of five holes, with a gap of one column between them."""
    return 1 <= col < COLUMNS and col % 6 != 0


def hole(name):
    """`e5`, or `T+5` for the + rail at the top, in column 5."""
    row = name[:2] if name[0] in "TB" else name[0]
    col = int(name[len(row) :])
    if len(row) == 2 and not in_rail(col):
        near = " or ".join(f"{row}{c}" for c in (col - 1, col + 1) if in_rail(c))
        sys.exit(f"{name}: the rails have no hole there, use {near}")
    return row, col


def strip(name):
    """The holes joined inside the breadboard share the same strip."""
    row, col = hole(name)
    if row in ("T+", "T-", "B+", "B-"):
        return row
    return ("top" if row in "fghij" else "bottom") + str(col)


def spoken(end):
    """How the list of wires names an end."""
    if end.startswith("J1."):
        pin = int(end[3:])
        return f"Pi {pin}" + (f" ({SUPPLY[pin]})" if pin in SUPPLY else "")
    if "." in end:
        return end.replace(".", " ")
    if end[0] in "TB":
        return f"{'top' if end[0] == 'T' else 'bottom'} {end[1].replace('-', '−')} rail"
    return end


def netlist(name):
    """The parts and the connections of a schematic, as KiCad understands them."""
    # KiCad writes its own files next to the ones it opens: it gets a copy.
    with tempfile.TemporaryDirectory() as folder:
        source, out = Path(folder) / f"{name}.kicad_sch", Path(folder) / "net.xml"
        source.write_bytes(file_of(name, ".kicad_sch").read_bytes())
        subprocess.run(
            ["kicad-cli", "sch", "export", "netlist", "--format", "kicadxml", "-o", out, source],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        return ElementTree.parse(out)


class Board:
    def __init__(self, name, title, notes=()):
        self.name, self.title, self.notes = name, title, notes
        self.below, self.above = [], []
        self.low = 660
        self.legs, self.points, self.wires, self.parts = {}, {}, [], []
        self.file = file_of(name, "-breadboard.svg")

    # Parts

    def leg(self, pin, place):
        if place in self.legs:
            sys.exit(f"{self.name}: {place} holds both {self.legs[place]} and {pin}")
        self.legs[place] = pin

    def at(self, place):
        row, col = hole(place)
        return column(col), ROWS[row]

    def text(self, x, y, text, size=11, anchor="middle", color="#222", weight="normal", layer=None):
        (self.above if layer is None else layer).append(
            f'<text x="{x:g}" y="{y:g}" font-size="{size}" text-anchor="{anchor}" '
            f'fill="{color}" font-weight="{weight}">{escape(text)}</text>'
        )

    def feet(self, *places):
        for place in places:
            x, y = self.at(place)
            self.below.append(f'<rect x="{x - 4}" y="{y - 4}" width="8" height="8" fill="#9aa0a6"/>')

    def chip(self, ref, label, pins, col, notch="left"):
        """A DIP chip across the middle gap, `col` being its leftmost column."""
        half = pins // 2
        for pin in range(1, pins + 1):
            low = pin <= half
            offset = pin - 1 if low else pins - pin
            if notch == "right":
                low, offset = not low, half - 1 - offset
            place = f"{'e' if low else 'f'}{col + offset}"
            self.leg(f"{ref}.{pin}", place)
            self.feet(place)
            x, y = self.at(place)
            self.text(x, y + (-10 if low else 17), str(pin), 9, color="#fff")
        x, end = column(col) - 9, column(col + half - 1) + 9
        self.below.append(
            f'<rect x="{x}" y="424" width="{end - x}" height="52" rx="3" fill="#33373b"/>'
        )
        dent = x if notch == "left" else end
        self.below.append(
            f'<path d="M{dent} 444 a6 6 0 0 {1 if notch == "left" else 0} 0 12 z" fill="#c9ccd0"/>'
        )
        self.text((x + end) / 2, 454, ref if half < 5 else f"{ref}  {label}", 11, color="#fff", weight="bold")
        first = f"{'e' if notch == 'left' else 'f'}{col if notch == 'left' else col + half - 1}"
        self.parts.append(f"{ref}: {label}, pin 1 in {first}")

    def two_legs(self, ref, label, first, second, kind):
        """A resistor, a diode (`first` is the side of the ring) or a capacitor."""
        for number, place in ((1, first), (2, second)):
            self.leg(f"{ref}.{number}", place)
        (x1, y), (x2, _) = self.at(first), self.at(second)
        self.above.append(f'<path d="M{x1} {y} H{x2}" stroke="#8b9096" stroke-width="3"/>')
        for x in (x1, x2):
            self.above.append(f'<circle cx="{x}" cy="{y}" r="3.5" fill="#8b9096"/>')
        middle = (x1 + x2) / 2
        if kind == "capacitor":
            self.above.append(
                f'<ellipse cx="{middle}" cy="{y}" rx="13" ry="7" fill="#e9a23b" stroke="#a86a10"/>'
            )
            self.text(middle, y + 3.5, ref, 9, weight="bold")
        else:
            width = abs(x2 - x1) - 24
            fill, ink = ("#ead7b0", "#222") if kind == "resistor" else ("#c4553a", "#fff")
            self.above.append(
                f'<rect x="{middle - width / 2}" y="{y - 7}" width="{width}" height="14" rx="5" '
                f'fill="{fill}" stroke="#7a5a33"/>'
            )
            if kind == "diode":
                ring = middle - width / 2 + 5 if x1 < x2 else middle + width / 2 - 9
                self.above.append(f'<rect x="{ring}" y="{y - 7}" width="4" height="14" fill="#111"/>')
            if kind == "resistor":
                self.stripes(min(x1, x2) + 12, width, y, bands(label))
                self.text(middle, y - 11, ref, 9, weight="bold")
            else:
                self.text(middle + 4, y + 3.5, ref, 9, color=ink, weight="bold")
        ring = f", ring in {first}" if kind == "diode" else ""
        self.parts.append(f"{ref}: {label}, {first} to {second}{ring}")
        if kind == "resistor":
            self.parts.append(f" {', '.join(bands(label))}")

    def stripes(self, left, width, y, colors):
        """The last band stands apart, as on most resistors."""
        for color, place in zip(colors, (0.16, 0.34, 0.52, 0.82)):
            self.above.append(
                f'<rect x="{left + width * place - 2.5:g}" y="{y - 6.5}" width="5" height="13" fill="{BANDS[color]}"/>'
            )

    def pot(self, ref, label, col):
        """A potentiometer, its legs two columns apart in row e."""
        places = [f"e{col + 2 * i}" for i in range(3)]
        for number, place in enumerate(places, 1):
            self.leg(f"{ref}.{number}", place)
        self.feet(*places)
        x = column(col + 2)
        self.below.append(
            f'<rect x="{x - 48}" y="384" width="96" height="88" rx="8" fill="#5b7083"/>'
            f'<circle cx="{x}" cy="424" r="25" fill="#d5dbe1" stroke="#33424f"/>'
            f'<path d="M{x} 424 V402" stroke="#33424f" stroke-width="4"/>'
        )
        self.text(x, 466, f"{ref}  {label}", 11, color="#fff", weight="bold")
        self.parts.append(f"{ref}: {label}, {', '.join(places)}")

    def switch(self, ref, label, col):
        """A push button across the middle gap. The legs that face each other
        over the gap are joined inside it."""
        places = []
        for number, c in ((1, col), (2, col + 2)):
            for row in "ef":
                self.leg(f"{ref}.{number}", f"{row}{c}")
                places.append(f"{row}{c}")
        self.feet(*places)
        x = column(col + 1)
        self.below.append(
            f'<rect x="{x - 28}" y="425" width="56" height="50" rx="4" fill="#4a4f55"/>'
            f'<circle cx="{x}" cy="450" r="15" fill="#e4e7ea" stroke="#222"/>'
        )
        self.text(x, 454, ref, 10, weight="bold")
        self.parts.append(f"{ref}: {label}, columns {col} and {col + 2}")

    def transistor(self, ref, label, col):
        """A TO-92 transistor in row e, its flat side towards row a: from left
        to right, its legs 1, 2 and 3, spread to fit three columns."""
        places = [f"e{col + i}" for i in range(3)]
        for number, place in enumerate(places, 1):
            self.leg(f"{ref}.{number}", place)
        self.feet(*places)
        x = column(col + 1)
        self.below.append(f'<path d="M{x - 27} 474 h54 v-10 a27 22 0 0 0 -54 0 z" fill="#33373b"/>')
        self.text(x, 456, ref, 11, color="#fff", weight="bold")
        for dx, name in zip((-STEP, 0, STEP), "EBC"):
            self.text(x + dx, 471, name, 9, color="#fff")
        self.parts.append(f"{ref}: {label}, {', '.join(places)}")
        self.parts.append(" emitter, base, collector; flat side towards row a")

    def outside(self, ref, label, x, terminals):
        """A part next to the breadboard. `terminals`: name shown, pin or None."""
        width = 44 * len(terminals)
        self.low = BOTTOM + 70
        self.below.append(
            f'<rect x="{x}" y="{BOTTOM - 14}" width="{width}" height="62" rx="8" fill="#e8eef4" stroke="#5b7083"/>'
        )
        for i, (shown, pin) in enumerate(terminals):
            tx = x + 22 + 44 * i
            self.below.append(f'<circle cx="{tx}" cy="{BOTTOM}" r="6" fill="#fff" stroke="#444"/>')
            self.text(tx, BOTTOM + 20, shown, 11)
            if pin:
                self.points[f"{ref}.{pin}"] = (tx, BOTTOM)
        self.text(x + width / 2, BOTTOM + 40, f"{ref}  {label}", 11, weight="bold")
        self.parts.append(f"{ref}: {label}, next to the breadboard")

    def din_socket(self, ref, label, x):
        """A female 5-pin DIN socket, 180°, in its real shape. The wires go to
        the back, where the pins are the mirror image of the front."""
        y, self.low = BOTTOM + 14, BOTTOM + 120
        for cx, side in ((x, "back"), (x + 230, "front")):
            fill, ink = ("#e8eef4", "#222") if side == "back" else ("#33373b", "#fff")
            self.below.append(
                f'<circle cx="{cx}" cy="{y}" r="58" fill="#b9c0c7" stroke="#5b636b"/>'
                f'<circle cx="{cx}" cy="{y}" r="52" fill="{fill}" stroke="#5b636b"/>'
                f'<path d="M{cx - 9} {y - 51} v13 h18 v-13 z" fill="#b9c0c7" stroke="#5b636b"/>'
            )
            for place, pin in enumerate("14253" if side == "back" else "35241"):
                # An arc of 180° away from the notch, a pin every 45°.
                angle = math.radians(180 - 45 * place)
                dx, dy = math.cos(angle), math.sin(angle)
                px, py = round(cx + 32 * dx, 1), round(y + 32 * dy, 1)
                self.below.append(
                    f'<circle cx="{px}" cy="{py}" r="5" fill="{"#fff" if side == "back" else "#111"}" stroke="#8b9096"/>'
                )
                self.text(cx + 44 * dx, y + 44 * dy + 4, pin, 11, color=ink, weight="bold", layer=self.below)
                if side == "back":
                    self.points[f"{ref}.{pin}"] = (px, py)
            self.text(cx, y + 76, f"{ref}  {label}, from the {side}", 11, weight="bold")
            self.text(cx, y + 92, "where the wires are soldered" if side == "back" else "where the cable goes", 11)
        self.parts.append(f"{ref}: {label}, next to the breadboard")

    def jack_socket(self, ref, label, x, ring=False, switch=False):
        """A jack socket. The places of its lugs depend on the model, so the plug
        in it shows which lug is which. `switch`: the contact that the tip
        pushes away when the plug goes in."""
        y, self.low = BOTTOM + 14, BOTTOM + (134 if switch else 120)
        metal, edge = "#d5dbe1", "#5b636b"
        self.below.append(
            f'<path d="M{x - 40} {y - 9} l8 -5 h14 l5 5 v18 l-5 5 h-14 l-8 -5 z" fill="{metal}" stroke="{edge}"/>'
            f'<rect x="{x - 13}" y="{y - 14}" width="6" height="28" fill="#111"/>'
            f'<rect x="{x - 7}" y="{y - 14}" width="77" height="28" fill="{metal}" stroke="{edge}"/>'
            f'<rect x="{x + 70}" y="{y - 26}" width="60" height="52" rx="6" fill="#33373b"/>'
            f'<path d="M{x + 130} {y} h26" stroke="#33373b" stroke-width="10"/>'
        )
        lugs = [("T", "tip", x - 25), ("S", "sleeve", x + 35)]
        if ring:
            self.below.append(f'<rect x="{x + 21}" y="{y - 14}" width="6" height="28" fill="#111"/>')
            lugs[1:] = [("R", "ring", x + 7), ("S", "sleeve", x + 48)]
        if switch:
            self.below.append(
                f'<path d="M{x - 80} {y} h22 l8 -7" fill="none" stroke="{edge}" stroke-width="4"/>'
                f'<circle cx="{x - 80}" cy="{y}" r="7" fill="{metal}" stroke="{edge}"/>'
            )
            lugs.append(("TN", "switch", x - 80))
            self.text(x + 50, y + 104, "switch: touches the tip only with no plug in", 11)
        for pin, name, px in lugs:
            self.points[f"{ref}.{pin}"] = (px, y)
            self.text(px, y + 30, name, 11, weight="bold", layer=self.below)
        self.text(x + 50, y + 60, f"{ref}  {label}", 11, weight="bold")
        self.text(x + 50, y + 76, "Plug from the side: solder each wire", 11)
        self.text(x + 50, y + 90, "to the lug that touches this part", 11)
        front = x + 290
        self.below.append(
            f'<circle cx="{front}" cy="{y}" r="30" fill="#b9c0c7" stroke="{edge}"/>'
            f'<circle cx="{front}" cy="{y}" r="22" fill="{metal}" stroke="{edge}"/>'
            f'<circle cx="{front}" cy="{y}" r="14" fill="#111"/>'
        )
        self.text(front, y + 46, f"{ref}, from the front", 11, weight="bold")
        self.parts.append(f"{ref}: {label}, next to the breadboard")

    # Wires

    def over(self, end):
        """The `via` step that arrives just above an end."""
        return f"c{(self.end(end)[0] - LEFT) / STEP}"

    def end(self, end):
        if end.startswith("J1."):
            pin = int(end[3:])
            x = HEADER["x"] + HEADER["step"] * ((pin - 1) // 2)
            return x, HEADER["odd" if pin % 2 else "even"]
        return self.points[end] if "." in end else self.at(end)

    def wire(self, start, stop, color, via=()):
        """`via`: `y190` goes there vertically, `c12` horizontally to a column."""
        x, y = self.end(start)
        points = [(x, y)]
        if start.startswith("J1.") and int(start[3:]) % 2 == 0:
            x += HEADER["step"] / 2  # between two pins of the other row
            points += [(x, y + 12)]
        for step in via:
            if step[0] == "y":
                y = float(step[1:])
            else:
                x = LEFT + STEP * float(step[1:])
            points.append((x, y))
        points.append(self.end(stop))
        self.wires.append((start, stop, color, points))

    # Check and output

    def nets(self):
        """The groups of connected pins, as in the netlist of the schematic."""
        groups = {}

        def root(node):
            groups.setdefault(node, node)
            while groups[node] != node:
                node = groups[node]
            return node

        def join(a, b):
            groups[root(a)] = root(b)

        for place, pin in self.legs.items():
            join("pin " + pin, strip(place))
        used = dict(self.legs)
        for start, stop, _, _ in self.wires:
            nodes = []
            for end in (start, stop):
                if end in used:
                    sys.exit(f"{self.name}: {end} is used twice")
                used[end] = "a wire"
                nodes.append("pin " + end if "." in end else strip(end))
            join(*nodes)
        found = {}
        for node in list(groups):
            if node.startswith("pin "):
                found.setdefault(root(node), set()).add(merged(node[4:]))
        return {frozenset(net) for net in found.values() if len(net) > 1}

    def check(self, tree):
        wanted = set()
        for net in tree.iter("net"):
            pins = {merged(f"{n.get('ref')}.{n.get('pin')}") for n in net.iter("node")}
            if len(pins) > 1:
                wanted.add(frozenset(pins))
        found = self.nets()
        if wanted != found:
            show = lambda nets: sorted(sorted(net) for net in nets)  # noqa: E731
            sys.exit(
                f"{self.name}: not the connections of the schematic\n"
                f"  only in the schematic: {show(wanted - found)}\n"
                f"  only on the breadboard: {show(found - wanted)}"
            )

    def background(self):
        out = []
        x, end = HEADER["x"] - 16, HEADER["x"] + HEADER["step"] * 19 + 16
        out.append(
            f'<rect x="{x}" y="{HEADER["even"] - 15}" width="{end - x}" height="58" rx="4" fill="#2f6b3c"/>'
        )
        self.text(x, 52, "Header of the Pi 3, 3+, 4 or 5, seen from above", 12, "start", weight="bold", layer=out)
        self.text(end, 52, "USB ports on this side →", 11, "end", "#555", layer=out)
        used = {end for wire in self.wires for end in wire[:2]}
        for pin in range(1, 41):
            px, py = self.end(f"J1.{pin}")
            on = f"J1.{pin}" in used
            out.append(
                f'<circle cx="{px}" cy="{py}" r="9" fill="{"#ffd84d" if on else "#dfe5df"}" stroke="#1d4527"/>'
            )
            self.text(px, py + 3, str(pin), 9, color="#111" if on else "#6b756d", layer=out)
            if on:
                label = f"{pin}  {SUPPLY.get(pin) or GPIO[pin]}"
                lx = px + (9 if pin % 2 == 0 else -2)
                out.append(
                    f'<text transform="translate({lx} 128) rotate(-90)" font-size="10" fill="#222">{label}</text>'
                )
        x, end = column(0) - 10, column(COLUMNS + 1) + 10
        out.append(
            f'<rect x="{x}" y="262" width="{end - x}" height="376" rx="8" fill="#fbfaf5" stroke="#b9b5a5"/>'
            f'<rect x="{x}" y="440" width="{end - x}" height="20" fill="#e6e3d8"/>'
        )
        for row, y in ROWS.items():
            rail = len(row) == 2
            if rail:
                color = RED if row[1] == "+" else "#2456b8"
                edge = y - 9 if row[1] == "+" else y + 9
                out.append(f'<path d="M{column(1)} {edge} H{column(COLUMNS - 1)}" stroke="{color}" stroke-width="1.5"/>')
            for side in (column(0), column(COLUMNS + 1)):
                self.text(side, y + 4, row[-1].replace("-", "−"), 11, color=color if rail else "#777", layer=out)
            for col in filter(in_rail if rail else None, range(1, COLUMNS + 1)):
                out.append(f'<rect x="{column(col) - 3}" y="{y - 3}" width="6" height="6" rx="1" fill="#b5b1a2"/>')
        for col in [1, *range(5, COLUMNS + 1, 5)]:
            for y in (329, 581):
                self.text(column(col), y, str(col), 9, color="#777", layer=out)
        return out

    def panel(self):
        out, y = [], 52
        self.text(PANEL, y, "Parts", 13, "start", weight="bold", layer=out)
        for part in self.parts:
            y += 18
            self.text(PANEL + (16 if part[0] == " " else 0), y, part.strip(), 11, "start", layer=out)
        y += 32
        self.text(PANEL, y, "Wires", 13, "start", weight="bold", layer=out)
        for start, stop, color, _ in self.wires:
            y += 18
            out.append(f'<path d="M{PANEL} {y - 4} h22" stroke="{color}" stroke-width="4"/>')
            self.text(PANEL + 32, y, f"{spoken(start)} → {spoken(stop)}", 11, "start", layer=out)
        y += 32
        self.text(PANEL, y, "Notes", 13, "start", weight="bold", layer=out)
        for note in (
            "Untested on hardware. Power off before wiring.",
            "The Pi supplies the circuit: no other power supply.",
            "3.3 V only, never 5 V.",
            "Wires that cross are not connected.",
            *self.notes,
        ):
            y += 18
            self.text(PANEL, y, note, 11, "start", layer=out)
        return out, y

    def svg(self):
        lines = []
        for _, _, color, points in self.wires:
            path = rounded(points)
            lines.append(f'<path d="{path}" fill="none" stroke="#fff" stroke-width="7" stroke-opacity="0.85"/>')
            lines.append(f'<path d="{path}" fill="none" stroke="{color}" stroke-width="3.5"/>')
            for x, y in (points[0], points[-1]):
                lines.append(f'<circle cx="{x:g}" cy="{y:g}" r="4" fill="{color}"/>')
        panel, low = self.panel()
        height = max(low + 24, self.low)
        body = [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height}" '
            f'width="{WIDTH}" height="{height}" font-family="Helvetica, Arial, sans-serif">',
            f"<title>{escape(self.title)}</title>",
            "<!-- Drawn by hardware/breadboard.py: change it there. SPDX-License-Identifier: CERN-OHL-S-2.0 -->",
            f'<rect width="{WIDTH}" height="{height}" fill="#fff"/>',
        ]
        self.text(LEFT, 26, self.title, 16, "start", weight="bold", layer=body)
        body += self.background() + self.below + lines + self.above + panel + ["</svg>"]
        return "\n".join(body) + "\n"

    def draw(self):
        self.check(netlist(self.name))
        self.file.write_text(self.svg(), encoding="utf-8")
        print(f"{self.name}: same connections as the schematic")


def merged(pin):
    """The supply pins of the header are interchangeable."""
    ref, number = pin.split(".")
    if ref == "J1" and int(number) in SUPPLY:
        return SUPPLY[int(number)]
    return pin


def rounded(points, radius=7):
    path = f"M{points[0][0]:g} {points[0][1]:g}"
    for (x0, y0), (x, y), (x2, y2) in zip(points, points[1:], points[2:]):
        before = ((x - x0) ** 2 + (y - y0) ** 2) ** 0.5 or 1
        after = ((x2 - x) ** 2 + (y2 - y) ** 2) ** 0.5 or 1
        a, b = min(radius, before / 2) / before, min(radius, after / 2) / after
        path += f" L{x - (x - x0) * a:g} {y - (y - y0) * a:g} Q{x:g} {y:g} {x + (x2 - x) * b:g} {y + (y2 - y) * b:g}"
    return path + f" L{points[-1][0]:g} {points[-1][1]:g}"


GPIO = {
    3: "SDA", 5: "SCL", 7: "GPIO4", 8: "TXD", 10: "RXD", 11: "GPIO17", 13: "GPIO27", 15: "GPIO22",
    19: "MOSI", 21: "MISO", 23: "SCLK", 24: "CE0", 29: "GPIO5", 31: "GPIO6",
    33: "GPIO13", 37: "GPIO26", 38: "GPIO20", 40: "GPIO21",
}  # fmt: skip


def rails(board):
    """Brings the supply of the top rails to the bottom ones."""
    board.wire("T+29", "B+29", RED)
    board.wire("T-28", "B-28", BLACK)


def mcp3008():
    b = Board(
        "mcp3008-potentiometers",
        "Potentiometers on an MCP3008",
        ["RV2 to RV7: same wiring, on CH1 to CH6 (e6 to e11).", "If the legs of a potentiometer do not fit,",
         "solder wires to them."],
    )  # fmt: skip
    b.chip("U1", "MCP3008-I/P", 16, 5)
    b.two_legs("C1", "100 nF", "g6", "g7", "capacitor")
    b.pot("RV1", "10 kΩ", 16)
    b.pot("RV8", "10 kΩ", 23)
    b.wire("J1.1", "T+1", RED, ["y250", "c1"])
    b.wire("J1.6", "T-3", BLACK, ["y240", "c3"])
    b.wire("J1.23", "j8", BLUE, ["y210", "c8"])
    b.wire("J1.21", "j9", GREEN, ["y220", "c9"])
    b.wire("J1.19", "j10", ORANGE, ["y230", "c10"])
    b.wire("J1.24", "j11", PURPLE, ["y240", "c11"])
    b.wire("j5", "T+4", RED)
    b.wire("j6", "T+5", RED)
    b.wire("j7", "T-7", BLACK)
    b.wire("j12", "T-13", BLACK)
    b.wire("c5", "c18", TEAL)
    b.wire("b12", "b25", BROWN)
    for col in (16, 23):
        b.wire(f"a{col}", f"B+{col}", RED)
        b.wire(f"a{col + 4}", f"B-{col + 4}", BLACK)
    rails(b)
    return b


def mcp23017(board):
    """The chip, turned so that the pins of the I2C bus are on the side of the Pi."""
    b = board
    b.chip("U2", "MCP23017-E/SP", 28, 5, notch="right")
    b.two_legs("C2", "100 nF", "g10", "g9", "capacitor")
    b.wire("J1.17", "T+13", RED, ["y250", "c13"])
    b.wire("J1.9", "T-11", BLACK, ["y240", "c11"])
    b.wire("J1.3", "j6", BLUE, ["y220", "c6"])
    b.wire("J1.5", "j7", GREEN, ["y210", "c7"])
    b.wire("J1.11", "c10", ORANGE, ["y230", "c3", f"y{ROWS['c']}"])
    b.wire("j10", "T+10", RED)
    b.wire("j9", "T-9", BLACK)
    for col, rail in ((5, 4), (6, 5), (7, 7)):
        b.wire(f"a{col}", f"B-{rail}", BLACK)
    b.wire("a8", "B+8", RED)
    return b


def mcp23017_switches():
    b = mcp23017(
        Board(
            "mcp23017-switches",
            "Switches on an MCP23017",
            ["The notch of U2 is on the right.", "SW2 to SW13: same wiring, on GPA1 to GPA6 (row e, 12 to 17)",
             "and GPB0 to GPB5 (row f, 18 to 13).", *PRESSED],
        )
    )  # fmt: skip
    b.switch("SW1", "first switch", 21)
    b.switch("SW14", "last switch", 25)
    b.wire("c11", "c21", TEAL)
    b.wire("h12", "h25", BROWN)
    b.wire("a23", "B-23", BLACK)
    b.wire("a27", "B-27", BLACK)
    rails(b)
    return b


ENCODER = [("A", "A"), ("B", "B"), ("SW", "S1"), ("C", "C"), ("GND", "S2")]
BARE = ["C: middle leg. SW and GND: the two legs of the button.",
        "Module: CLK is A, DT is B, and one GND wire replaces C and GND."]  # fmt: skip
PRESSED = ["A button that stays on: turn it by a quarter turn."]


def mcp23017_encoders():
    b = mcp23017(
        Board(
            "mcp23017-encoders",
            "Encoders on an MCP23017",
            ["The notch of U2 is on the right.", "ENC2: same wiring, on GPA3 to GPA5 (e14 to e16).",
             "ENC3: same wiring, on GPB0 to GPB2 (f18 to f16).", *BARE,
             "The + of a module goes to the + rail."],
        )
    )  # fmt: skip
    b.outside("ENC1", "first encoder", 150, ENCODER)
    b.outside("ENC4", "last encoder", 410, ENCODER)
    encoder(b, "ENC1", ["a11", "a12", "a13"], [(670, 0), (660, 0), (650, 0)], 15)
    for pin, start, row, col, y, color in (
        ("A", "g15", "g", 20, 670, TEAL), ("B", "h14", "h", 21, 660, BROWN), ("S1", "i13", "i", 22, 650, PURPLE),
    ):  # fmt: skip
        b.wire(start, f"ENC4.{pin}", color, [f"c{col}", f"y{y}", b.over(f"ENC4.{pin}")])
    ground(b, "ENC4", 25)
    rails(b)
    return b


def encoder(b, ref, places, lanes, rail):
    for pin, place, (y, _), color in zip(("A", "B", "S1"), places, lanes, (TEAL, BROWN, PURPLE)):
        b.wire(place, f"{ref}.{pin}", color, [f"y{y}", b.over(f"{ref}.{pin}")])
    ground(b, ref, rail)


def ground(b, ref, rail):
    for i, pin in enumerate(("C", "S2")):
        b.wire(f"B-{rail + 2 * i}", f"{ref}.{pin}", BLACK, ["y645", b.over(f"{ref}.{pin}")])


def gpio_switches():
    b = Board(
        "gpio-switches",
        "Switches on the Pi",
        ["SW2 to SW16: same wiring, on the other free pins.", *PRESSED],
    )
    b.switch("SW1", "first switch", 7)
    b.switch("SW17", "last switch", 17)
    b.wire("J1.9", "T-11", BLACK, ["y240", "c11"])
    b.wire("J1.7", "j7", BLUE, ["y230", "c7"])
    b.wire("J1.13", "j17", GREEN, ["y230", "c17"])
    b.wire("j9", "T-9", BLACK)
    b.wire("j19", "T-19", BLACK)
    return b


def gpio_encoders():
    b = Board("gpio-encoders", "Encoders on the Pi", ["ENC2 to ENC4: same wiring, on the pins of the guide.", *BARE,
                                                   "The + of a module goes to Pi 17 (3.3 V)."])
    b.outside("ENC1", "first encoder", 110, ENCODER)
    b.outside("ENC5", "last encoder", 410, ENCODER)
    b.wire("J1.39", "B-29", BLACK, ["y255", "c29"])
    b.wire("J1.29", "e5", BLUE, ["y202", "c5"])
    b.wire("J1.31", "e6", GREEN, ["y211", "c6"])
    b.wire("J1.33", "e7", ORANGE, ["y220", "c7"])
    b.wire("J1.37", "e20", BLUE, ["y229", "c20"])
    b.wire("J1.38", "e21", GREEN, ["y238", "c21"])
    b.wire("J1.40", "e22", ORANGE, ["y247", "c22"])
    encoder(b, "ENC1", ["a5", "a6", "a7"], [(650, 0), (660, 0), (670, 0)], 13)
    encoder(b, "ENC5", ["a20", "a21", "a22"], [(650, 0), (660, 0), (670, 0)], 26)
    return b


ARC = ["Socket: check the numbers moulded next to the pins,", "and solder wires to them."]


def midi_din_out():
    b = Board("midi-din-out", "MIDI DIN output", ARC)
    b.two_legs("R1", "33 Ω, 0.5 W", "c5", "c10", "resistor")
    b.two_legs("R2", "10 Ω, 0.25 W", "c16", "c20", "resistor")
    b.din_socket("J2", "MIDI OUT", 300)
    b.wire("J1.1", "e5", RED, ["y250", "c5"])
    b.wire("J1.6", "e13", BLACK, ["y240", "c13"])
    b.wire("J1.8", "e20", BLUE, ["y230", "c20"])
    b.wire("a10", "J2.4", TEAL, ["y655", b.over("J2.4")])
    b.wire("a13", "J2.2", BLACK)
    b.wire("a16", "J2.5", BROWN, ["y655", b.over("J2.5")])
    return b


def midi_din_in():
    b = Board("midi-din-in", "MIDI DIN input", [*ARC, "Pin 2 of the socket and pin 3 of U3 stay free."])
    b.chip("U3", "H11L1M", 6, 14)
    b.two_legs("C3", "100 nF", "g14", "g15", "capacitor")
    b.two_legs("R4", "470 Ω, 0.25 W", "h20", "h16", "resistor")
    b.two_legs("R3", "220 Ω, 0.25 W", "c10", "c14", "resistor")
    b.two_legs("D1", "1N4148", "b14", "b17", "diode")
    b.din_socket("J3", "MIDI IN", 300)
    b.wire("J1.1", "T+5", RED, ["y250", "c5"])
    b.wire("J1.6", "T-10", BLACK, ["y240", "c10"])
    b.wire("J1.10", "j16", BLUE, ["y230", "c16"])
    b.wire("j14", "T+14", RED)
    b.wire("j15", "T-15", BLACK)
    b.wire("j20", "T+20", RED)
    b.wire("d15", "d17", BROWN)
    b.wire("a10", "J3.4", TEAL, ["y655", b.over("J3.4")])
    b.wire("a17", "J3.5", BROWN, ["y655", b.over("J3.5")])
    return b


LUGS = ["Socket: find its lugs with a multimeter, on a cable plugged in,", "and solder wires to them."]


def cv_input():
    b = Board("cv-input", "CV input, 0 to 5 V", [*LUGS, "Before inserting U1, measure a10: 3.3 V at most."])
    b.chip("U4", "MCP6002-I/P", 8, 10)
    b.chip("U1", "MCP3008-I/P", 16, 20)
    b.two_legs("C4", "100 nF", "g10", "g9", "capacitor")
    b.two_legs("C1", "100 nF", "g21", "g22", "capacitor")
    b.two_legs("R5", "100 kΩ", "c5", "c1", "resistor")
    b.two_legs("R6", "180 kΩ", "d5", "d9", "resistor")
    b.two_legs("R7", "1 kΩ", "d18", "d14", "resistor")
    b.two_legs("D2", "BAT85", "h1", "h5", "diode")
    b.two_legs("D3", "BAT85", "b5", "b9", "diode")
    b.jack_socket("J4", "CV IN", 120)
    b.wire("J1.1", "T+3", RED, ["y250", "c3"])
    b.wire("J1.6", "T-7", BLACK, ["y240", "c7"])
    b.wire("J1.23", "j23", BLUE, ["y210", "c23"])
    b.wire("J1.21", "j24", GREEN, ["y220", "c24"])
    b.wire("J1.19", "j25", ORANGE, ["y230", "c25"])
    b.wire("J1.24", "j26", PURPLE, ["y240", "c26"])
    for col in (1, 10, 20, 21):
        b.wire(f"j{col}", f"T+{col}", RED)
    for col in (9, 13, 22, 27):
        b.wire(f"j{col}", f"T-{col}", BLACK)
    for col in (9, 13):
        b.wire(f"a{col}", f"B-{col}", BLACK)
    b.wire("e5", "f5", TEAL)
    b.wire("a5", "a12", TEAL, ["y572", "c12"])
    b.wire("d10", "d11", BROWN)
    b.wire("c10", "c14", BROWN)
    b.wire("h11", "h12", BROWN)
    b.wire("b18", "b27", GREEN)
    b.wire("a1", "J4.T", TEAL, ["y655", b.over("J4.T")])
    b.wire("B-5", "J4.S", BLACK, ["y645", b.over("J4.S")])
    rails(b)
    return b


def gate_input():
    b = Board("gate-input", "Gate input", [*LUGS, "Before connecting Pi 13, measure g18: 3.3 V at most."])
    b.transistor("Q1", "2N3904", 14)
    b.two_legs("R8", "47 kΩ", "d15", "d9", "resistor")
    b.two_legs("R9", "100 kΩ", "b15", "b20", "resistor")
    b.two_legs("R10", "10 kΩ", "h22", "h18", "resistor")
    b.two_legs("D4", "1N4148", "c15", "c10", "diode")
    b.jack_socket("J5", "GATE IN", 245)
    b.wire("J1.1", "T+3", RED, ["y250", "c3"])
    b.wire("J1.6", "T-7", BLACK, ["y240", "c7"])
    b.wire("J1.13", "j18", BLUE, ["y230", "c18"])
    b.wire("j22", "T+22", RED)
    b.wire("d16", "f18", PURPLE, ["c18"])
    b.wire("a10", "B-10", BLACK)
    b.wire("a14", "B-14", BLACK)
    b.wire("a20", "B-20", BLACK)
    b.wire("a9", "J5.T", TEAL)
    b.wire("B-13", "J5.S", BLACK)
    b.wire("T-29", "B-29", BLACK)
    return b


def sustain_pedal():
    b = Board(
        "sustain-pedal",
        "On/off pedal",
        [*LUGS, "For a pedal that is closed at rest."],
    )
    b.two_legs("R11", "10 kΩ", "i12", "i16", "resistor")
    b.two_legs("R12", "1 kΩ", "g20", "g16", "resistor")
    b.jack_socket("J6", "pedal", 245, switch=True)
    b.wire("J1.1", "T+3", RED, ["y250", "c3"])
    b.wire("J1.6", "T-7", BLACK, ["y240", "c7"])
    b.wire("J1.15", "j20", BLUE, ["y230", "c20"])
    b.wire("j12", "T+11", RED)
    b.wire("f16", "e16", TEAL)
    b.wire("a16", "J6.T", TEAL, ["y665", b.over("J6.T")])
    b.wire("B-5", "J6.TN", BLACK, ["y645", b.over("J6.TN")])
    b.wire("B-13", "J6.S", BLACK, ["y645", b.over("J6.S")])
    b.wire("T-29", "B-29", BLACK)
    return b


def half_damper_pedal():
    b = Board(
        "half-damper-pedal",
        "Half-damper pedal on an MCP3008",
        [*LUGS, "More pedals: same wiring, on CH1 to CH7 (e6 to e12)."],
    )
    b.chip("U1", "MCP3008-I/P", 16, 5)
    b.two_legs("C1", "100 nF", "g6", "g7", "capacitor")
    b.two_legs("C5", "100 nF", "c15", "c13", "capacitor")
    b.two_legs("R15", "1 kΩ", "d15", "d19", "resistor")
    b.two_legs("R14", "100 kΩ", "c23", "c19", "resistor")
    b.two_legs("R13", "220 Ω", "d23", "d27", "resistor")
    b.jack_socket("J7", "pedal", 330, ring=True)
    b.wire("J1.1", "T+1", RED, ["y250", "c1"])
    b.wire("J1.6", "T-3", BLACK, ["y240", "c3"])
    b.wire("J1.23", "j8", BLUE, ["y210", "c8"])
    b.wire("J1.21", "j9", GREEN, ["y220", "c9"])
    b.wire("J1.19", "j10", ORANGE, ["y230", "c10"])
    b.wire("J1.24", "j11", PURPLE, ["y240", "c11"])
    b.wire("j5", "T+4", RED)
    b.wire("j6", "T+5", RED)
    b.wire("j7", "T-7", BLACK)
    b.wire("j12", "T-13", BLACK)
    b.wire("b5", "b15", TEAL)
    b.wire("a13", "B-13", BLACK)
    b.wire("a23", "B+23", RED)
    b.wire("a19", "J7.R", TEAL, ["y655", b.over("J7.R")])
    b.wire("a27", "J7.T", BROWN, ["y675", b.over("J7.T")])
    b.wire("B-17", "J7.S", BLACK, ["y645", b.over("J7.S")])
    rails(b)
    return b


LAYOUTS = (
    mcp3008, mcp23017_switches, mcp23017_encoders, gpio_switches, gpio_encoders, midi_din_out, midi_din_in,
    sustain_pedal, half_damper_pedal, cv_input, gate_input,
)  # fmt: skip


if __name__ == "__main__":
    for layout in LAYOUTS:
        layout().draw()
