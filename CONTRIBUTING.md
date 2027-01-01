# Contributing

MidiWeaver is at an early stage, and there are several ways to help:

- **Say what does not work**, or what is hard to understand: [open an issue](https://github.com/MidiWeaver/MidiWeaver/issues/new/choose). A security problem is [told in private](SECURITY.md).
- **[Translate the web page](#translate-the-web-page)**: you do not need to know how to program, nor to install anything.
- **[Change the code](#change-the-code)** or the documentation. Please open an issue before a large change.

Issues, pull requests and the documentation are in English. Simple English is fine.

## Translate the web page
Each language is one file of [`web/src/languages`](web/src/languages), named after its [code](https://en.wikipedia.org/wiki/List_of_ISO_639_language_codes): `de.json` for German, `pt-BR.json` for the Portuguese of Brazil. Nothing else has to change: the page finds the file and adds the language to its list.

### Propose a language
All of this is done on the GitHub website, with an account.

1. Look at the [issues](https://github.com/MidiWeaver/MidiWeaver/issues) and the [pull requests](https://github.com/MidiWeaver/MidiWeaver/pulls), in case someone has begun the same language. If not, open an issue to say that you begin.
2. Open [`en.json`](web/src/languages/en.json) and copy all of it, with the button *Copy raw file*.
3. Go back to [the folder](web/src/languages), then *Add file* and *Create new file*. GitHub offers to make your own copy of the project, a *fork*: accept.
4. Name the file, for example `de.json`, and paste.
5. On the first line, write the name of the language in that language: `"language": "Deutsch"`.
6. Translate what is on the right of each `:`, as explained below. **You do not have to do everything**: remove the lines that you leave for later, and the page shows them in English.
7. Press *Commit changes*, then *Propose changes* and *Create pull request*. Say in a few words how well you know the language.

To correct a language that is already there, open its file and press the pencil.

### What to translate

| In the file | What to do |
|---|---|
| `"close": "Close"` | Translate the right side only. The left side is how the page finds the text. |
| `"switchTo": "Switch to {scene}"` | Keep `{scene}` as it is: the page puts a name there. You can move it in the sentence. |
| `"buttons": { "one": "{count} button", "other": "{count} buttons" }` | Give the plurals that your language has. `other` is always needed; some languages also have `zero`, `two`, `few` or `many`. |
| `"thru": ["Direct", "Lets everything through"]` | A name, then what it means. Keep both, in this order. |

- **Keep the names short**: many are on buttons, and the page also has to fit on a phone.
- **Keep the words of MIDI** that musicians use as they are in your language, such as *CC*, *pitch bend* or *aftertouch*. [Vocabulary](docs/vocabulary.md) explains those of MidiWeaver. Use the same word for the same thing everywhere.
- If a text is not clear, look at [the French](web/src/languages/fr.json), or ask in the pull request.
- Numbers, percentages and lists such as "a, b and c" need no translation: the browser writes them.
- Translate it yourself, or read again all that a tool has translated: a wrong word is worse than an English one.

### What happens next
The checks start once a maintainer has allowed them. They say which text is wrong, for example if `{scene}` has been lost, and list those that are not translated yet, which is not an error. Someone then looks at the page in your language, and may ask you to shorten a few texts.

Later, new texts appear in English until someone translates them. English and French are always complete.

The messages about errors in the files come from the engine, and are only in English. The font of the page has the Latin letters: other ones are shown with a font of the device. Languages written from right to left need more work in the page first: open an issue.

### See it in the page
This is optional. From the sources, [as for any change of the page](web/README.md), `npm test` checks the file and `npm run dev` shows it.

## Change the code

### Setup
The Rust version is pinned in `rust-toolchain.toml` and installed by `rustup`. Building needs the ALSA headers (`sudo apt install libasound2-dev pkg-config`). `cargo deny` is installed with:

```sh
cargo install cargo-deny --version 0.22.3 --locked
```

### Checks
Run these before opening a pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

Those of the web page are in [its own README](web/README.md).

The CI also installs the Debian package in Debian (`packaging/test.sh`), and shows which lines the tests run: open the run, then the summary of *Coverage*. No percentage is required. Lines that need a real device cannot run there. To see the same thing:

```sh
rustup component add llvm-tools
cargo install cargo-llvm-cov --version 0.9.4 --locked
cargo llvm-cov --workspace --continuous-mode --open
```

### Rules
- Code, comments, commits and documentation are in English.
- Small commits, each with its tests. Commits are kept as they are: pull requests are rebased onto `main`.
- Do not change an expected result in `tests/scenarios/` to make a test pass.
- Discuss new dependencies and changes to the TOML format or the CI workflows first.
- Dependencies must be GPL-3.0 compatible and published at least 7 days ago. A release that fixes a published security advisory (RustSec or GitHub) does not wait: say so in the pull request.
- Do not copy code from other projects.
- Say what was tested on real hardware, and on which Raspberry Pi.

## Change the documentation
The pages are in `docs/`. They are read on GitHub, on the [site](https://midiweaver.github.io/MidiWeaver/) and in the package, so links go from file to file. A new page must be in one of the lists of [`docs/README.md`](docs/README.md), or for a node in the table of [`docs/nodes/README.md`](docs/nodes/README.md): they make the menu of the site.

To see the site, and check its links:

```sh
cargo install mdbook --version 0.5.4 --locked
python3 site/build.py --open
```

It is published each time `main` changes.

## Merging
Changes reach `main` through the merge queue, once the CI checks pass, discussions are resolved and the pull request is approved.

## License
Contributions are under GPL-3.0-or-later.
