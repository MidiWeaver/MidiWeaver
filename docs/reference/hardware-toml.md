# hardware.toml

What is connected to this Pi, with a name for each. These names are used in [`setup.toml`](setup-toml.md).

```toml
panic = "red_button"

[inputs.keyboard]
type = "midi"
device = "KeyStep"

[inputs.cutoff]
type = "cc"
source = "keyboard"
channel = 1
cc = 74

[inputs.pot]
type = "adc"
chip = "mcp3008"
bus = "spi0.0"
channel = 0

[inputs.red_button]
type = "switch"
chip = "mcp23017"
bus = "i2c-1"
pin = "GPA0"
interrupt = "GPIO17"

[outputs.synth]
type = "midi"
device = "USB MIDI"
```

## Inputs: `[inputs.<name>]`

### type = "midi"
A MIDI device. Gives all its messages (type `midi`). See [USB MIDI devices](../hardware/usb-midi.md).

| Key | Values | Default |
|---|---|---|
| `device` | a part of the port name, in any case | required |
| `usb_id` | `"vendor:product"` | – |
| `usb_serial` | text | – |
| `usb_path` | such as `"1-1.3"` | – |

A port whose whole name equals `device` wins over partial matches. Every `usb_` key given must match.

### type = "cc"
One CC of a MIDI device, used as a control.

| Key | Values | Default |
|---|---|---|
| `source` | the name of a `midi` input | required |
| `channel` | 1..16 | required |
| `cc` | 0..127 | required |
| `as` | `unipolar`, `bipolar`, `on_off`, `selector` | [depends on the CC](midi-messages.md#control-changes) |

| `as` | Conversion | Typical use |
|---|---|---|
| `unipolar` | 0..127 to 0.0..1.0 | knob, fader, breath |
| `bipolar` | 0..127 to -1.0..1.0, 64 being 0 | pan |
| `on_off` | on from 64 | pedal, button |
| `selector` | equal zones, as many as the patch asks for | choosing a sound or a chord |

- `on_off` and `selector` report changes only.
- The CC also stays in the messages of its device: if the whole device is routed too, the CC still passes there. To leave it out, use [`filter`](../nodes/filter.md) with `except_cc`.
- `relative`, for encoders, will come later: brands encode it in different ways.

### type = "pitchbend", "aftertouch" or "program"
Another message of a MIDI device, used as a control.

```toml
[inputs.wheel]
type = "pitchbend"
source = "keyboard"
channel = 1
```

| `type` | Message | `as` accepts |
|---|---|---|
| `pitchbend` | Pitch Bend | `bipolar` (default), `unipolar`, `selector` |
| `aftertouch` | Channel Pressure | `unipolar` (default), `on_off`, `selector` |
| `program` | Program Change | `selector` |

`source` and `channel` are required, as for a CC.

- `pitchbend` has 14 bits. Values that would give the same CC twice in a row are not sent.
- `aftertouch` is the pressure of the whole channel. The pressure of each key (polyphonic) cannot be a control.
- `program` gives its own number as the position: program 2 is position 2, counting from 0. A program beyond the last position does nothing.
- `on_off` and `selector` report changes only.
- The message also stays in the messages of its device. To leave it out, use [`filter`](../nodes/filter.md) with `except_type`.

### type = "adc"
A potentiometer. See [MCP3008](../hardware/mcp3008.md).

| Key | Values | Default |
|---|---|---|
| `chip` | `"mcp3008"` | required |
| `bus` | such as `"spi0.0"` | required |
| `channel` | 0..7 | required |
| `deadband` | 0..1023 | 4 |
| `as` | `unipolar`, `selector` | `unipolar` |

As a selector, more than 16 positions give a warning: they are hard to reach by hand.

### type = "switch"
A switch or a button. Gives an `on_off`, on when closed. See [MCP23017](../hardware/mcp23017.md).

| Key | Values | Default |
|---|---|---|
| `chip` | `"mcp23017"` | required |
| `bus` | such as `"i2c-1"` | required |
| `address` | 0x20..0x27 | 0x20 |
| `pin` | `GPA0`..`GPA6`, `GPB0`..`GPB6` | required |
| `interrupt` | `GPIO0`..`GPIO27` | required |
| `debounce_ms` | 0..1000 | 10 |

All the switches of a chip share the same `interrupt`; two chips cannot.

## Outputs: `[outputs.<name>]`
### type = "midi"
A MIDI device, with the same keys as a [MIDI input](#type--midi).

### type = "midi_din"
A MIDI OUT socket wired to the Pi. See [MIDI DIN output](../hardware/midi-din-out.md).

| Key | Values | Default |
|---|---|---|
| `port` | a serial port, such as `"ttyAMA0"` | `"ttyAMA0"` |

Two outputs cannot use the same port.

## Panic
`panic = "<name of a switch>"`, at the top of the file, before any `[...]`. Closing this switch releases every note, and resets the sustain pedal, the pitch bend and the channel aftertouch.
