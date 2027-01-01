#!/usr/bin/env python3
"""Turns what a command of the CI has printed into a summary, in Markdown.

Usage: python3 .github/summary.py tests|deny|coverage <file> >> "$GITHUB_STEP_SUMMARY"
       python3 .github/summary.py badge <file> > coverage.svg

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


TEST_CODE = re.compile(r"^#\[cfg\(test\)\]\n(?:pub )?mod tests \{$", re.M)


def run_lines(text):
    """From what `cargo llvm-cov report --lcov` writes: by file, how many lines
    there are, and how many of them the tests run. The tests themselves do not
    count: they all run."""
    files = {}
    for record in text.split("end_of_record"):
        file = re.search(r"^SF:(.+)$", record, re.M)
        if not file or re.search(r"/crates/checks/|/test_support\.rs$", file[1]):
            continue
        source = Path(file[1]).read_text(encoding="utf-8")
        tests = TEST_CODE.search(source)
        end = source[: tests.start()].count("\n") if tests else source.count("\n") + 1
        counts = [int(count) for line, count in re.findall(r"^DA:(\d+),(\d+)", record, re.M) if int(line) <= end]
        if counts:
            files[re.sub(r"^.*/crates/", "", file[1])] = (len(counts), sum(count > 0 for count in counts))
    return files


def total(files):
    return tuple(sum(column) for column in zip(*files))


def share(count, covered):
    """Rounded down: 100% means all of them."""
    return 1000 * covered // count / 10


def coverage(text):
    """A line for each crate, then the files that the tests run the least."""
    files = run_lines(text)
    if not files:
        return "❌ The coverage was not measured.\n"
    crates = {}
    for name, lines in files.items():
        crates.setdefault(name.split("/")[0], []).append(lines)
    row = lambda name, lines: f"| {name} | {lines[0]} | {lines[0] - lines[1]} | {share(*lines)}% |"
    header = ["| {} | Lines | Not run | Run |", "|---|--:|--:|--:|"]
    lines = [header[0].format("Crate"), header[1]]
    lines += [row(f"`{name}`", total(files)) for name, files in crates.items()]
    lines.append(row("**Total**", total(files.values())))
    least = sorted((share(*lines), name, lines) for name, lines in files.items() if share(*lines) < 90)
    if least:
        lines += ["", "The files below 90%:", "", header[0].format("File"), header[1]]
        lines += [row(f"`{name}`", lines) for _, name, lines in least]
    return "\n".join(lines) + "\n"


def badge(text):
    """The image of the README, from the same report. It says nothing of good or bad."""
    value = f"{share(*total(run_lines(text).values()))}%"
    return f"""\
<svg xmlns="http://www.w3.org/2000/svg" width="102" height="20" role="img" aria-label="Coverage: {value}">
  <title>Coverage: {value}</title>
  <clipPath id="a"><rect width="102" height="20" rx="3"/></clipPath>
  <g clip-path="url(#a)"><path fill="#444d56" d="M0 0h62v20H0z"/><path fill="#0366d6" d="M62 0h40v20H62z"/></g>
  <g fill="#fff" text-anchor="middle" font-family="DejaVu Sans,Verdana,sans-serif" font-size="11">
    <text x="31" y="14" textLength="54">Coverage</text><text x="82" y="14">{value}</text>
  </g>
</svg>
"""


def summary(kind, text):
    plain = re.sub(r"\x1b\[[0-9;]*m", "", text)
    return {"tests": tests, "deny": deny, "coverage": coverage, "badge": badge}[kind](plain)


if __name__ == "__main__":
    file = Path(sys.argv[2])
    # The command may not have run, because a step before it failed.
    print(summary(sys.argv[1], file.read_text(encoding="utf-8") if file.exists() else ""))
