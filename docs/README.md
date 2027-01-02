# MidiWeaver documentation

<img src="logo.svg" alt="" width="480">

MidiWeaver runs on a Raspberry Pi. It takes MIDI streams and physical controls, combines and transforms them, and sends the result to your synthesizers. For example, it can:

- merge a keyboard and a controller into one MIDI channel;
- turn a potentiometer into a CC, or a switch into a note;
- play a whole chord from one key, and change the kind of chord with a knob;
- play arpeggios in time with a drum machine;
- make a filter or a volume move with each key;
- change everything at once with a button, between two parts of a song.

You describe this in a few text files, without programming.

**Status:** the first version (v0) is written, but it has not been tried on a real Raspberry Pi yet.

## Start here
1. [Getting started](getting-started.md): install MidiWeaver and run a first example.
2. [Concepts](concepts.md): scenes, routes, patches, flows and nodes.
3. [Vocabulary](vocabulary.md): every word in a few lines, to come back to.
4. [Build, install and test on a Pi](pi-test.md): the whole box, step by step.

## MIDI devices
- [Connect a MIDI device](guides/midi-devices.md): which connection to choose, and what goes together
- [USB](hardware/usb-midi.md)
- [DIN output](hardware/midi-din-out.md), wired to the Pi
- [DIN input](hardware/midi-din-in.md), wired to the Pi
- [Bluetooth](hardware/bluetooth-midi.md)
- [FluidSynth](guides/fluidsynth.md): a synthesizer on the Pi itself

## Guides
- [Change a setting while playing](guides/live-control.md)
- [Avoid jumps with a knob](guides/pickup.md)
- [Use endless encoders](guides/encoders.md)
- [Follow a tempo](guides/tempo.md)
- [Play arpeggios](guides/arpeggios.md)
- [Make a sound move](guides/envelopes.md)
- [Make a movement that repeats](guides/lfos.md)
- [Combine several controls](guides/combine-controls.md)
- [Use scenes](guides/scenes.md)
- [Start with the Pi](guides/start-with-the-pi.md)
- [See and set MidiWeaver in a browser](guides/web.md)
- [Send to Ableton Live](guides/ableton-live.md)
- [Get help from an assistant](guides/assistant.md)
- [Solve a problem](guides/troubleshooting.md)

## Reference
- [Commands](reference/commands.md)
- [`hardware.toml`](reference/hardware-toml.md): what is connected
- [`setup.toml`](reference/setup-toml.md): routes and scenes
- [`patches/<name>.toml`](reference/patch-toml.md): transformations
- [System patches](reference/system-patches.md): the ones built in
- [MIDI messages and CCs](reference/midi-messages.md): names, ranges and types
- [Nodes](nodes/README.md): one page each

## Hardware
- [Overview](hardware/README.md): what is supported, on which Pi
- [Potentiometers, with an MCP3008](hardware/mcp3008.md)
- [Switches, with an MCP23017](hardware/mcp23017.md)
- [Switches, directly on the Pi](hardware/gpio-switches.md)
- [Encoders](hardware/encoders.md)
- [On/off pedals](hardware/sustain-pedal.md)
- [Half-damper pedals](hardware/half-damper-pedal.md)

## For developers
- [Design](design.md) and long-term direction
- [From a key to a sound](pipeline.md): the path of each event through the engine
- [v0 specification](spec-v0.md)
- [The web page](../web/README.md): how to build it and test it
- [Logo, icon and colours](../media/README.md): which file to use, and where
