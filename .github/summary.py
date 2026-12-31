#!/usr/bin/env python3
"""Turns what a command of the CI has printed into a summary, in Markdown.

Usage: python3 .github/summary.py tests|deny <file> >> "$GITHUB_STEP_SUMMARY"

It decides nothing: the commands themselves make the job fail.
"""

import re
import sys
from pathlib import Path

TARGET = re.compile(r"^\s+(?:Running (?:unittests )?(\S+) \((\S+)\)|Doc-tests (\S+))$")
RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored;")
FAILED = re.compile(r"^test (.+?)(?: - should panic)? \.\.\. FAILED$")


def tests(text):
    """What `cargo test` prints: a line for each crate, then the tests that failed."""
    crates, failed, crate, name = {}, [], None, None
    for line in text.splitlines():
        if target := TARGET.match(line):
            file, binary, documented = target.groups()
            # target/debug/build/<crate>/<hash>/out/<name>-<hash>
            folder = re.search(r"/build/([^/]+)/", binary or "")
            crate = documented or (folder[1] if folder else re.sub(r"-[0-9a-f]+$", "", Path(binary).name))
            crate, name = crate.replace("_", "-"), file or "documentation"
            # Counted once its results are there: a test program can crash.
            crates.setdefault(crate, {})[name] = None
        elif result := RESULT.match(line):
            if crate:
                crates[crate][name] = [int(number) for number in result.groups()]
        elif test := FAILED.match(line):
            failed.append((crate, name, test[1]))
    if not crates:
        return "❌ The tests did not run.\n"
    lines = ["| | Crate | Passed | Failed | Ignored |", "|---|---|--:|--:|--:|"]
    totals, crashed = [0, 0, 0], []
    for crate, files in crates.items():
        counts = [sum(column) for column in zip([0, 0, 0], *filter(None, files.values()))]
        stopped = [file for file, result in files.items() if result is None]
        crashed += [(crate, file) for file in stopped]
        totals = [a + b for a, b in zip(totals, counts)]
        lines.append(f"| {'❌' if counts[1] or stopped else '✅'} | {crate} | {counts[0]} | {counts[1]} | {counts[2]} |")
    lines.append(f"| | **Total** | **{totals[0]}** | **{totals[1]}** | **{totals[2]}** |")
    lines += [""] + [f"- `{crate}`, `{file}`: stopped before its results" for crate, file in crashed]
    lines += [f"- `{crate}`, `{file}`: `{test}`" for crate, file, test in failed]
    return "\n".join(lines) + "\n"


CHECKS = {
    "advisories": "No known vulnerability",
    "licenses": "Licences accepted",
    "bans": "No banned crate",
    "sources": "Origins accepted",
}


def deny(text):
    """What `cargo deny check` prints: its last line, and the titles of what it found."""
    results = dict(re.findall(rf"\b({'|'.join(CHECKS)}) (ok|FAILED)\b", text))
    if not results:
        return "❌ The dependencies were not checked.\n"
    lines = ["| | Dependencies |", "|---|---|"]
    lines += [f"| {'✅' if results[c] == 'ok' else '❌'} | {title} |" for c, title in CHECKS.items() if c in results]
    lines.append("")
    for level, sort, title in dict.fromkeys(re.findall(r"^(error|warning)\[([\w-]+)\]: (.+)$", text, re.M)):
        lines.append(f"- {level}: {title.replace('`', chr(39))} ({sort})")
    return "\n".join(lines) + "\n"


def summary(kind, text):
    plain = re.sub(r"\x1b\[[0-9;]*m", "", text)
    return {"tests": tests, "deny": deny}[kind](plain)


if __name__ == "__main__":
    file = Path(sys.argv[2])
    # The command may not have run, because a step before it failed.
    print(summary(sys.argv[1], file.read_text(encoding="utf-8") if file.exists() else ""))
