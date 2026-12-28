# Kickoff prompt for Claude Code

## Step 0: publish the starter kit
Target repository: https://github.com/MidiWeaver/MidiWeaver

1. Find `midiweaver-kit.zip` (working directory, attachments or Downloads). If you cannot find it, ask me for its path.
2. Clone the repository (or use the current clone) and look at its content. If it already has files that the kit would overwrite, show me the differences and wait.
3. Extract the kit at the repository root, including hidden files. Do not commit the zip itself.
4. Commit as "Add project starter kit" and push to `main`. Never force push. If the push is refused, tell me why instead of working around it.
5. Show me the list of pushed files.

## Then
Read CLAUDE.md, docs/spec-v0.md and docs/design.md. Before writing code, list any ambiguity or contradiction you find, including the "To confirm" section of the spec, and wait for my answers.

Then proceed step by step, stopping after each for my review:
1. Cargo workspace (`core`, `io`, `engine`), `deny.toml`, and a minimal GitHub Actions CI (fmt, clippy, tests, cargo-deny, ARM64 build), actions pinned by SHA, read-only token.
2. `core`: configuration loading, validation, `midiweaver check`.
3. `core`: scenario runner and use case 1.
4. Chords and note tracking (use case 3), with property tests.
5. ADC and switch logic in `core` (use case 2), with simulated inputs.
6. `io`: ALSA MIDI, then MCP3008 and MCP23017 drivers.
7. Install and test instructions for a real Raspberry Pi, and a latency measurement procedure.
