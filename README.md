# MidiWeaver

<img src="docs/logo.svg" alt="" width="480">

[![CI](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/ci.yml?query=branch%3Amain)
[![Security audit](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/audit.yml/badge.svg?branch=main)](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/audit.yml)
[![Coverage](https://raw.githubusercontent.com/MidiWeaver/MidiWeaver/badges/coverage.svg)](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/ci.yml?query=branch%3Amain)

MidiWeaver combines and transforms incoming MIDI streams and physical inputs (GPIO, SPI, I2C) into new MIDI streams, on a Raspberry Pi.

For example, it can merge a keyboard and a controller, turn a potentiometer into a CC, or play a chord from one key and change it with a knob. You describe this in a few text files, without programming, and a web page shows it and changes it.

**Status:** the first version (v0) is written, but it has not been tried on a real Raspberry Pi yet.

- [Getting started](docs/getting-started.md): install MidiWeaver and run an example
- [Documentation](https://midiweaver.github.io/MidiWeaver/) (or [its files](docs/README.md)): concepts, guides, reference and hardware
- [Contributing](CONTRIBUTING.md): report a problem, translate the web page or change the code
- For developers: [design](docs/design.md) and [v0 specification](docs/spec-v0.md)

## License

- Hardware sources, in `hardware/`: CERN-OHL-S-2.0 (see [hardware/LICENSE](hardware/LICENSE)).
- Everything else: GPL-3.0-or-later (see [LICENSE](LICENSE)).
