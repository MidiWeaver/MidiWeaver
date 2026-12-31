#!/usr/bin/env python3
"""Usage: python3 .github/test_summary.py"""

import unittest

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


if __name__ == "__main__":
    unittest.main()
