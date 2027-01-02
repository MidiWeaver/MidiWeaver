# MidiWeaver: instructions for Claude Code

Read `docs/spec-v0.md` before writing code. `docs/design.md` gives the long-term direction; do not implement anything from it that is outside v0.

## Language
Code, comments, commits and documentation are in English. The maintainer may talk to you in French; answer in French.

## Architecture
Cargo workspace:
- `crates/core`: configuration loading, events, values, nodes, routing, note tracking. No ALSA, no Pi dependency, no hardware I/O. It may read configuration files. Time and hardware I/O are injected.
- `crates/io`: ALSA MIDI (`midir`), SPI and I2C via Linux interfaces (`spidev`, `i2c-dev`, `gpiochip`). Never access Broadcom registers directly (must work on Pi 5).
- `crates/engine`: the `midiweaver` binary.
- `crates/checks`: tests that need `unsafe`, such as counting allocations. The only crate where it is allowed; nothing depends on it.

## Rules
- The real-time path does no disk access, no network wait and no blocking log.
- Never edit an expected result in `tests/scenarios/` to make a test pass. If you think one is wrong, stop and ask.
- Ask before changing CI workflows, adding a dependency, or changing the TOML format.
- Dependencies must be GPL-3.0 compatible. Do not adopt a release (crate, action or tool) published less than 7 days ago. Exception: a release that fixes a published security advisory (RustSec or GitHub) is adopted at once, after reading its changes, and the pull request says so.
- Do not copy code from other projects.
- Never claim something works on hardware unless the maintainer has tested it.
- Support for a piece of hardware comes with its Raspberry Pi connection guide in `docs/`, in the same pull request. Raspberry Pi 3, 3+, 4 and 5 are all covered.
- Each hardware component also gets its own KiCad schematic and PDF export in its folder, `hardware/<name>/`, in that pull request: components are drawn connected by wires, one component per schematic. Of several identical parts (pots, switches), draw the first and the last, with a note between them.
- The parts must suit a breadboard: chips in DIP packages, the others through-hole, never surface-mount (SMD). The schematic and the list of parts give the package and the exact reference of each chip. The list of parts and the breadboard layout give the colour code of each resistor.
- Each schematic comes with a breadboard layout, drawn by `hardware/breadboard.py`, which checks that both have the same connections. Connectors are drawn in their real shape, saying from which side. The connection guide shows it, and says how the circuit is supplied.
- The steps and the conventions for a circuit are in the skill `.claude/skills/midiweaver-circuit/`: read it before changing `hardware/`, `docs/hardware/` or the DIN guides of `docs/midi/`.

## Git workflow
- `main` only changes through a pull request and the merge queue (rebase). Never push to it directly.
- One branch per feature, started from the latest `main`. Open its pull request when it is ready for review, without asking first, then watch it until it is merged or closed.
- Small adjustments and fixes can share one pull request, even when they are not related: one commit for each.
- Never merge, queue or bypass a rule without the maintainer's explicit agreement.
- Exception, agreed by the maintainer: the daily task for Dependabot may push fixes to the branches of the pull requests that `dependabot[bot]` opened, and queue, without asking, those for which all of this is true:
  - On the latest commit, every required check is green, and no other one has failed or still runs. Nobody asked for a change.
  - Only Dependabot and this task have pushed to the branch.
  - The new version keeps what the old one could do: not a major version, nor for `0.x` versions a change of the `x`.
  - The rules above on dependencies hold, and nothing had to change in `crates/*/src`, nor in the CI workflows beyond the version of an action.

  The others wait for the maintainer, even once they are fixed.

## Commands
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo deny check`
- `hardware/kicad.sh python3 hardware/check.py`, after changing `hardware/`, the connection guides or the hardware of an example (needs Docker)
- `python3 site/build.py`, after changing `docs/` (needs mdBook)

Work in small steps, each with tests and its own commit.
