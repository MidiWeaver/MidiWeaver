# MidiWeaver

MidiWeaver combines and transforms incoming MIDI streams and physical inputs (GPIO, SPI, I2C) into new MIDI streams, on a Raspberry Pi.

**Status:** design stage. Nothing is usable yet.

- Design: [docs/design.md](docs/design.md)
- First milestone: [docs/spec-v0.md](docs/spec-v0.md)
- Wiring: [docs/hardware.md](docs/hardware.md)
- USB MIDI devices: [docs/midi-usb.md](docs/midi-usb.md)

## Install
Untested on hardware. For now the engine can only check a configuration and list MIDI ports. Download `midiweaver-arm64-deb` from the latest run of the [CI workflow](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/ci.yml?query=branch%3Amain) (GitHub login needed), unzip it on a Raspberry Pi with a 64-bit OS, then:

```sh
sudo apt install ./midiweaver_*_arm64.deb
midiweaver check /usr/share/doc/midiweaver/examples/01-merge
midiweaver ports
```

## License

Software: GPL-3.0-or-later (see `LICENSE`).
