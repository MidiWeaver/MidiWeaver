#!/usr/bin/env python3
"""Usage: python3 .github/test_summary.py"""

import tempfile
import unittest
from pathlib import Path

from summary import summary

RUN = """\
   Compiling midiweaver-core v0.0.0
     Running unittests src/lib.rs (target/debug/build/midiweaver-core/f138/out/midiweaver_core-f138)

running 2 tests
test notes::one ... ok
test notes::two ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.29s

     Running tests/clock.rs (target/debug/build/midiweaver-core/55e5/out/clock-55e5)

running 2 tests
test starts ... ok
test stops ... FAILED

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

   Doc-tests midiweaver_core

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
"""


class Tests(unittest.TestCase):
    def test_adds_up_the_files_of_a_crate(self):
        self.assertIn("| ❌ | midiweaver-core | 6 | 1 | 1 |", summary("tests", RUN))
        self.assertIn("| **6** | **1** | **1** |", summary("tests", RUN))

    def test_names_what_failed(self):
        self.assertIn("- `midiweaver-core`, `tests/clock.rs`: `stops`", summary("tests", RUN))

    def test_a_program_that_crashed_is_not_a_success(self):
        crashed = summary("tests", RUN[: RUN.index("test starts")])
        self.assertIn("| ❌ | midiweaver-core | 2 | 0 | 1 |", crashed)
        self.assertIn("- `midiweaver-core`, `tests/clock.rs`: stopped before its results", crashed)

    def test_no_test_is_not_a_success(self):
        self.assertIn("❌ The tests did not run", summary("tests", "error: could not compile `midiweaver-core`"))
        self.assertIn("❌ The dependencies were not checked", summary("deny", ""))

    def test_dependencies(self):
        found = summary(
            "deny",
            "\x1b[1m\x1b[38;5;9merror[vulnerability]\x1b[0m\x1b[1m: Reads `out` of bounds\x1b[0m\n"
            "advisories \x1b[31mFAILED\x1b[0m, bans \x1b[32mok\x1b[0m, licenses \x1b[32mok\x1b[0m\n",
        )
        self.assertIn("| ❌ | No known vulnerability |", found)
        self.assertIn("| ✅ | Licences accepted |", found)
        self.assertNotIn("Origins", found)
        self.assertIn("- error: Reads 'out' of bounds (vulnerability)", found)

    def test_coverage(self):
        with tempfile.TemporaryDirectory() as folder:
            def file(name, source, counts):
                path = Path(folder, "crates", name)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(source)
                lines = "".join(f"DA:{line},{count}\n" for line, count in enumerate(counts, 1))
                return f"SF:{path}\n{lines}end_of_record\n"

            tested = "a\n" * 3 + "#[cfg(test)]\nmod tests {\n" + "b\n" * 5
            report = file("core/src/a.rs", tested, [9, 0, 1, 1, 1, 1, 1, 1, 1, 1])
            report += file("io/src/b.rs", "a\n" * 2000, [1] * 1999 + [0])
            report += file("checks/src/lib.rs", "a\n", [0])
            found = summary("coverage", report)
            self.assertIn("| `core` | 3 | 1 | 66.6% |", found)
            self.assertIn("| `io` | 2000 | 1 | 99.9% |", found)
            self.assertIn("| **Total** | 2003 | 2 | 99.9% |", found)
            self.assertIn("| `core/src/a.rs` | 3 | 1 | 66.6% |", found)
            self.assertNotIn("b.rs", found)
            self.assertNotIn("checks", found)
            self.assertIn(">99.9%<", summary("badge", report))
        self.assertIn("❌ The coverage was not measured", summary("coverage", ""))


if __name__ == "__main__":
    unittest.main()
