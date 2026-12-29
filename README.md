# MidiWeaver

MidiWeaver combines and transforms incoming MIDI streams and physical inputs (GPIO, SPI, I2C) into new MIDI streams, on a Raspberry Pi.

**Status:** design stage. Nothing is usable yet.

- Design: [docs/design.md](docs/design.md)
- Setups, routes and reusable patches: [docs/patches.md](docs/patches.md)
- MIDI messages and CCs, with their types: [docs/midi-messages.md](docs/midi-messages.md)
- First milestone: [docs/spec-v0.md](docs/spec-v0.md)
- Wiring: [docs/hardware.md](docs/hardware.md)
- USB MIDI devices: [docs/midi-usb.md](docs/midi-usb.md)

## Install
Untested on hardware. The engine runs MIDI routes; and reads potentiometers and switches ([wiring](docs/hardware.md)). Download `midiweaver-arm64-deb` from the latest run of the [CI workflow](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/ci.yml?query=branch%3Amain) (GitHub login needed), unzip it on a Raspberry Pi with a 64-bit OS, then:

```sh
sudo apt install ./midiweaver_*_arm64.deb
midiweaver check /usr/share/doc/midiweaver/examples/01-merge
midiweaver ports
```

To run a configuration, see [docs/midi-usb.md](docs/midi-usb.md#run). To try everything on a Pi and measure latency, follow [docs/pi-test.md](docs/pi-test.md).

## License

- Hardware sources, in `hardware/`: CERN-OHL-S-2.0 (see [hardware/LICENSE](hardware/LICENSE)).
- Everything else: GPL-3.0-or-later (see [LICENSE](LICENSE)).
