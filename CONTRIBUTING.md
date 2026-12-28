# Contributing

MidiWeaver is at an early stage. Please open an issue before a large change.

## Setup
The Rust version is pinned in `rust-toolchain.toml` and installed by `rustup`. Building needs the ALSA headers (`sudo apt install libasound2-dev pkg-config`). `cargo deny` is installed with:

```sh
cargo install cargo-deny --version 0.22.3 --locked
```

## Checks
Run these before opening a pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

## Rules
- Code, comments, commits and documentation are in English.
- Small commits, each with its tests. Commits are kept as they are: pull requests are rebased onto `main`.
- Do not change an expected result in `tests/scenarios/` to make a test pass.
- Discuss new dependencies and changes to the TOML format or the CI workflows first.
- Dependencies must be GPL-3.0 compatible and published at least 7 days ago. A release that fixes a published security advisory (RustSec or GitHub) does not wait: say so in the pull request.
- Do not copy code from other projects.
- Say what was tested on real hardware, and on which Raspberry Pi.

## Merging
Changes reach `main` through the merge queue, once the three CI checks pass, discussions are resolved and the pull request is approved.

## License
Contributions are under GPL-3.0-or-later.
