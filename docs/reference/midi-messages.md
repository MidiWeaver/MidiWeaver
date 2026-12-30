# MIDI messages and their types

What each MIDI value becomes in MidiWeaver. Quantities are normalised: they go from 0.0 to 1.0, or from -1.0 to 1.0 when they have a neutral position. Channels, notes and numbers keep their MIDI value. [Concepts](../concepts.md#values-are-normalised) explains why.

## Types

| Type | Range in MidiWeaver | Conversion from a 7-bit MIDI value |
|---|---|---|
| `unipolar` | 0.0..1.0 | value / 127 |
| `bipolar` | -1.0..1.0 | 0 gives -1, 64 gives 0, 127 gives 1 |
| `on_off` | off or on | on from 64 |
| `selector` | position 0..n-1 | n equal zones, as many as the patch asks for; with 128 positions, the exact value. A program is already a position: see [below](#channel-messages) |

`unipolar` and `bipolar` are the two numeric types.

A value that no node changes comes out as it went in.

## Channel messages
In the status byte, `n` is the channel. A CC, a note, a channel pressure, a pitch bend and a program change can be named as controls in [`hardware.toml`](hardware-toml.md#type--pitchbend-aftertouch-or-program). Their type below is the default. A note named as a control is a single pad or key, and is an `on_off` by default. Polyphonic pressure cannot be a control.

| Message | Status | Parameter | MIDI range | Type | Range in MidiWeaver | Notes |
|---|---|---|---|---|---|---|
| all of these | – | channel | 0..15 | `channel` | 1..16 | counted from 1, as on most devices |
| Note On | `9n` | note | 0..127 | `note` | 0..127 | 60 is middle C, called C3 or C4 depending on the brand |
| | | velocity | 0..127 | `unipolar` | 0.0..1.0 | velocity 0 is a note off |
| Note Off | `8n` | note | 0..127 | `note` | 0..127 | |
| | | release velocity | 0..127 | `unipolar` | 0.0..1.0 | ignored by many synthesizers |
| Polyphonic Pressure | `An` | note | 0..127 | `note` | 0..127 | |
| | | pressure | 0..127 | `unipolar` | 0.0..1.0 | one value per key |
| Control Change | `Bn` | number | 0..127 | `cc` | 0..127 | |
| | | value | 0..127 | see [below](#control-changes) | | |
| Program Change | `Cn` | program | 0..127 | `selector` | position 0..127 | the position is the program itself, not a zone; many devices display 1..128 |
| Channel Pressure | `Dn` | pressure | 0..127 | `unipolar` | 0.0..1.0 | also called aftertouch, one value for all keys |
| Pitch Bend | `En` | position | -8192..8191 | `bipolar` | -1.0..1.0 | 14 bits; sent as 0..16383, 8192 being the centre |

## System messages
They have no channel, and give no value to a control. Routes pass them on, unless they have a [`filter`](../nodes/filter.md) that keeps something else, or drops `clock` or `sysex`. The Timing Clock of one device can also give the [tempo](../guides/tempo.md). The outputs that receive the clock of `[clock]` take no other one from the routes.

| Message | Status | Passed on |
|---|---|---|
| System Exclusive (SysEx) | `F0` | yes |
| MTC Quarter Frame, Song Position, Song Select, Tune Request | `F1`, `F2`, `F3`, `F6` | yes |
| Timing Clock, Start, Continue, Stop | `F8`, `FA`, `FB`, `FC` | yes |
| Active Sensing | `FE` | no: it only concerns the cable it arrives on |
| System Reset | `FF` | yes |

## Control changes
A CC named in `hardware.toml` is read with the default type below:

```toml
[inputs.pedal]
type = "cc"
source = "keyboard"
channel = 1
cc = 64             # on_off, because CC 64 is the sustain pedal
```

**`as` overrides it.** MIDI gives a meaning to each number, but many controllers use the numbers freely: a fader may well send CC 0 or CC 64. The default type then does not suit it:

```toml
[inputs.fader_1]
type = "cc"
source = "controller"
channel = 1
cc = 64
as = "unipolar"      # here, a fader
```

"none" means that `as` is required: the value of this CC is a command or the number of something, not the position of a control.

| CC | Name | MIDI values | Default type | Notes |
|---|---|---|---|---|
| 0 | Bank Select | 0..127 | `selector` | coarse part of the bank number, used with CC 32 and before a Program Change: see [`to_program`](../nodes/to_program.md#banks) |
| 1 | Modulation Wheel | 0..127 | `unipolar` | |
| 2 | Breath Controller | 0..127 | `unipolar` | |
| 3 | undefined | 0..127 | `unipolar` | |
| 4 | Foot Controller | 0..127 | `unipolar` | a continuous pedal |
| 5 | Portamento Time | 0..127 | `unipolar` | |
| 6 | Data Entry | 0..127 | `unipolar` | value of the parameter chosen by CC 98 to 101 |
| 7 | Channel Volume | 0..127 | `unipolar` | |
| 8 | Balance | 0..127 | `bipolar` | 0 left, 64 centre, 127 right |
| 9 | undefined | 0..127 | `unipolar` | |
| 10 | Pan | 0..127 | `bipolar` | 0 left, 64 centre, 127 right |
| 11 | Expression | 0..127 | `unipolar` | a part of the channel volume |
| 12 | Effect Control 1 | 0..127 | `unipolar` | |
| 13 | Effect Control 2 | 0..127 | `unipolar` | |
| 14..15 | undefined | 0..127 | `unipolar` | |
| 16..19 | General Purpose 1 to 4 | 0..127 | `unipolar` | often the knobs of a controller |
| 20..31 | undefined | 0..127 | `unipolar` | |
| 32 | Bank Select, fine part | 0..127 | `selector` | |
| 33..63 | Fine part of CC 1 to 31 | 0..127 | `unipolar` | adds 7 bits to the CC 32 numbers lower; MidiWeaver does not combine them yet |
| 64 | Sustain Pedal | ≤ 63 off, ≥ 64 on | `on_off` | `as = "unipolar"` for a half-pedal |
| 65 | Portamento | ≤ 63 off, ≥ 64 on | `on_off` | |
| 66 | Sostenuto | ≤ 63 off, ≥ 64 on | `on_off` | |
| 67 | Soft Pedal | ≤ 63 off, ≥ 64 on | `on_off` | |
| 68 | Legato Footswitch | ≤ 63 off, ≥ 64 on | `on_off` | |
| 69 | Hold 2 | ≤ 63 off, ≥ 64 on | `on_off` | |
| 70 | Sound Variation | 0..127 | `unipolar` | Sound Controller 1 |
| 71 | Timbre | 0..127 | `unipolar` | Sound Controller 2; often the resonance of the filter |
| 72 | Release Time | 0..127 | `unipolar` | Sound Controller 3 |
| 73 | Attack Time | 0..127 | `unipolar` | Sound Controller 4 |
| 74 | Brightness | 0..127 | `unipolar` | Sound Controller 5; often the cutoff of the filter |
| 75..79 | Sound Controllers 6 to 10 | 0..127 | `unipolar` | use depends on the synthesizer |
| 80..83 | General Purpose 5 to 8 | 0..127 | `unipolar` | `as = "on_off"` for the devices that use them as switches |
| 84 | Portamento Control | 0..127 | none | the note the glide starts from |
| 85..87 | undefined | 0..127 | `unipolar` | |
| 88 | High Resolution Velocity Prefix | 0..127 | `unipolar` | fine part of the velocity of the next note |
| 89..90 | undefined | 0..127 | `unipolar` | |
| 91 | Effect 1 Depth | 0..127 | `unipolar` | usually the reverb |
| 92 | Effect 2 Depth | 0..127 | `unipolar` | usually the tremolo |
| 93 | Effect 3 Depth | 0..127 | `unipolar` | usually the chorus |
| 94 | Effect 4 Depth | 0..127 | `unipolar` | usually the detune |
| 95 | Effect 5 Depth | 0..127 | `unipolar` | usually the phaser |
| 96 | Data Increment | ignored | none | adds one to the current parameter |
| 97 | Data Decrement | ignored | none | takes one from the current parameter |
| 98..99 | Non-Registered Parameter Number (NRPN) | 0..127 | none | fine, then coarse part |
| 100..101 | Registered Parameter Number (RPN) | 0..127 | none | fine, then coarse part |
| 102..119 | undefined | 0..127 | `unipolar` | |
| 120 | All Sound Off | 0 | none | cuts every sound at once |
| 121 | Reset All Controllers | 0 | none | |
| 122 | Local Control | 0 off, 127 on | `on_off` | connects a keyboard to its own sounds |
| 123 | All Notes Off | 0 | none | |
| 124 | Omni Mode Off | 0 | none | |
| 125 | Omni Mode On | 0 | none | |
| 126 | Mono Mode On | 0..16 | none | number of channels |
| 127 | Poly Mode On | 0 | none | |

Synthesizers may use some numbers for something else: their MIDI implementation chart has the last word.
