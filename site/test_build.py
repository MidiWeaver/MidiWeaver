#!/usr/bin/env python3
"""Tests of build.py, without mdBook: python3 site/test_build.py"""

import pathlib
import tempfile
import unittest

import build


class Site(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = pathlib.Path(folder.name).resolve()
        self.write("docs/README.md", "## Use\n1. [A](a.md): first.\n- [Nodes](nodes/README.md)\n- [Page](../web/README.md)\n")
        self.write("docs/a.md", "# A")
        self.write("docs/nodes/README.md", "| [`lfo`](lfo.md) | moves |")
        self.write("docs/nodes/lfo.md", "# lfo")
        self.write("hardware/pot.svg", "<svg/>")
        self.write("web/README.md", "# Web")

    def write(self, name, text):
        file = self.root / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
        return file

    def moved(self, text, page="docs/nodes/lfo.md"):
        drawings = set()
        result = build.move_links(self.root / page, text, drawings, self.root)
        return result, [drawing.name for drawing in drawings]

    def test_a_drawing_is_copied(self):
        self.assertEqual(
            self.moved("![A pot](../../hardware/pot.svg)"),
            ("![A pot](../drawings/pot.svg)", ["pot.svg"]),
        )
        self.assertEqual(
            self.moved("[it](../hardware/pot.svg)", "docs/a.md")[0], "[it](drawings/pot.svg)"
        )

    def test_the_rest_opens_on_github(self):
        text, _ = self.moved("[`web`](../../web/README.md#use)")
        self.assertEqual(text, f"[`web`]({build.GITHUB}web/README.md#use)")

    def test_the_other_links_stay(self):
        for link in ("[a](../a.md#b)", "[b](#b)", "[c](https://example.com/x.svg)"):
            self.assertEqual(self.moved(link)[0], link)
        self.assertEqual(self.moved("[n](README.md#b)")[0], "[n](index.md#b)")

    def test_code_stays(self):
        for code in ("`[a](../../web/README.md)`", "```\n[a](../../nothing.md)\n```"):
            self.assertEqual(self.moved(code)[0], code)

    def test_a_missing_file_is_an_error(self):
        with self.assertRaisesRegex(build.Problem, "nothing.md does not exist"):
            self.moved("[a](../../nothing.md)")

    def test_the_menu(self):
        self.assertEqual(
            build.menu(self.root / "docs").splitlines()[2:],
            [
                "[MidiWeaver](README.md)",
                "",
                "# Use",
                "",
                "- [A](a.md)",
                "- [Nodes](nodes/README.md)",
                "  - [`lfo`](nodes/lfo.md)",
            ],
        )

    def test_a_page_cannot_be_forgotten(self):
        self.write("docs/b.md", "# B")
        with self.assertRaisesRegex(build.Problem, "b.md"):
            build.menu(self.root / "docs")

    def test_links_that_lead_nowhere(self):
        self.write("site/index.html", '<h1 id="top">A</h1><a href="b/c.html#here">c</a>')
        page = self.write("site/b/c.html", '<h2 id="here">C</h2><a href="../index.html#top">a</a>')
        self.assertIn("2 pages, 2 links", build.check(self.root / "site"))
        page.write_text('<h2 id="there">C</h2><img src="no.svg">')
        with self.assertRaises(build.Problem) as problem:
            build.check(self.root / "site")
        self.assertIn("index.html: b/c.html#here", str(problem.exception))
        self.assertIn("b/c.html: no.svg", str(problem.exception))

    def test_the_copies_of_the_logo_are_the_same(self):
        for copy, original in (
            ("docs/logo.svg", "media/midiweaver-logo.svg"),
            ("web/public/icon.svg", "media/midiweaver-icon-small.svg"),
        ):
            self.assertEqual((build.ROOT / copy).read_bytes(), (build.ROOT / original).read_bytes(), copy)


if __name__ == "__main__":
    unittest.main()
