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
A MIDI device on USB or [Bluetooth](../hardware/bluetooth-midi.md), or a program that receives MIDI, such as [FluidSynth](../guides/fluidsynth.md). Gives all its messages (type `midi`). See [Connect a MIDI device](../guides/midi-devices.md).

| Key | Values | Default |
|---|---|---|
| `device` | a part of the port name, in any case | required |
| `usb_id`, only on USB | `"vendor:product"` | – |
| `usb_serial`, only on USB | text | – |
| `usb_path`, only on USB | such as `"1-1.3"` | – |

A port whose whole name equals `device` wins over partial matches. Every `usb_` key given must match.

### type = "midi_din"
A MIDI IN socket wired to the Pi. Gives all its messages (type `midi`). See [MIDI DIN input](../hardware/midi-din-in.md).

| Key | Values | Default |
|---|---|---|
| `port` | a serial port, such as `"ttyAMA0"` | `"ttyAMA0"` |

Two inputs cannot use the same port. An input and an output can: they are the two directions of one port.

### type = "cc"
One CC of a MIDI device, used as a control.

| Key | Values | Default |
|---|---|---|
| `source` | the name of a `midi` or `midi_din` input | required |
| `channel` | 1..16 | required |
| `cc` | 0..127 | required |
| `as` | `unipolar`, `bipolar`, `on_off`, `selector` | [depends on the CC](midi-messages.md#control-changes) |
| `pickup` | `true`, `false`; `true` needs `unipolar` or `bipolar` | `false` |
| `toggle` | `true`, `false`; `true` needs `on_off`: see [Toggle](#toggle) | `false` |
| `exclusive` | `true`, `false`: see [Exclusive](#exclusive) | `false` |

| `as` | Conversion | Typical use |
|---|---|---|
| `unipolar` | 0..127 to 0.0..1.0 | knob, fader, breath |
| `bipolar` | 0..127 to -1.0..1.0, 64 being 0 | pan |
| `on_off` | on from 64 | pedal, button |
| `selector` | equal zones, as many as the patch asks for | choosing a sound or a chord |

- `on_off` and `selector` report changes only.
- With `pickup`, the control sends a CC only once it has reached the value in use. See [Avoid jumps with a knob](../guides/pickup.md).
- The CC also stays in the messages of its device, unless it is [exclusive](#exclusive).

**An endless encoder that sends movements** needs two more keys. See [Use endless encoders](../guides/encoders.md).

| Key | Values | Default |
|---|---|---|
| `right`, `left` | the values received for one click each way: 1 and 127, 65 and 63, or 1 and 65, in either order | both required |
| `steps` | 1..1000, the clicks from one end to the other; not for a `selector` | 64 |

`as` can then be `unipolar`, `bipolar` or `selector`, and `pickup` is refused.

### type = "note"
One pad or key of a MIDI device, used as a button. See [Which note does my pad send?](../guides/troubleshooting.md#which-cc-does-my-knob-send)

```toml
[inputs.pad_1]
type = "note"
source = "controller"
channel = 10
note = 36
```

| Key | Values | Default |
|---|---|---|
| `source` | the name of a `midi` or `midi_din` input | required |
| `channel` | 1..16 | required |
| `note` | 0..127 | required |
| `as` | `on_off`, `unipolar` | `on_off` |
| `release` | `"keep"`, `"zero"`; needs `as = "unipolar"` | `"keep"` |
| `toggle` | `true`, `false`; `true` needs `on_off`: see [Toggle](#toggle) | `false` |
| `exclusive` | `true`, `false`: see [Exclusive](#exclusive) | `false` |

- `on_off`: on when the pad is hit, however hard, and off when it is released.
- `unipolar`: the velocity, 0..127 to 0.0..1.0. When the pad is released, `"keep"` leaves the value until the next hit, for example to set a volume, and `"zero"` gives 0, for an effect that lasts as long as the pad is held.
- The same pad can be named several times, to read it in several ways.
- The note also stays in the messages of its device, unless it is [exclusive](#exclusive). To leave out all the pads at once, if they have their own channel, use [`filter`](../nodes/filter.md) with `except_channels`.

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

`source` and `channel` are required, as for a CC. `exclusive` is optional.

- `pitchbend` has 14 bits. Values that would give the same CC twice in a row are not sent.
- `aftertouch` is the pressure of the whole channel. The pressure of each key (polyphonic) cannot be a control.
- `program` gives its own number as the position: program 2 is position 2, counting from 0. A program beyond the last position does nothing.
- `on_off` and `selector` report changes only.
- The message also stays in the messages of its device, unless it is [exclusive](#exclusive).

### type = "adc"
A potentiometer. See [MCP3008](../hardware/mcp3008.md).

| Key | Values | Default |
|---|---|---|
| `chip` | `"mcp3008"` | required |
| `bus` | such as `"spi0.0"` | required |
| `channel` | 0..7 | required |
| `deadband` | 0..1023 | 4 |
| `as` | `unipolar`, `selector` | `unipolar` |
| `pickup` | `true`, `false`; `true` needs `unipolar` | `false` |

With `pickup`, it sends a CC only once it has reached the value in use. See [Avoid jumps with a knob](../guides/pickup.md).

As a selector, more than 16 positions give a warning: they are hard to reach by hand.

### type = "switch"
A switch or a button. Gives an `on_off`, on when closed.

| Key | Values | Default |
|---|---|---|
| `pin` | [where it is wired](#where-it-is-wired) | required |
| `debounce_ms` | 0..1000 | 10 |
| `toggle` | `true`, `false`: see [Toggle](#toggle) | `false` |

### type = "encoder"
An endless encoder wired to the Pi. See [Encoders](../hardware/encoders.md) for its settings, and [Use endless encoders](../guides/encoders.md) for what it does.

| Key | Values | Default |
|---|---|---|
| `pins` | [where it is wired](#where-it-is-wired): a list of two, A then B | required |
| `as` | `unipolar`, `bipolar`, `selector` | `unipolar` |
| `steps` | 1..1000, the clicks from one end to the other; not for a `selector` | 64 |
| `clicks_per_pulse` | 1, 2, 4 | 1 |

```toml
[inputs.encoder]
type = "encoder"
pins = ["GPIO5", "GPIO6"]
```

### Change what a control gives: through
`through` is a list of [nodes](../nodes/README.md), as in a patch. The control goes through them before anything else reads it: this is the place for what is always true of it, such as a pedal wired the other way, or the point where a continuous pedal counts as down.

```toml
[inputs.sustain]
type = "cc"
source = "controller"
channel = 1
cc = 4
through = [{ node = "to_on_off", threshold = 0.4 }]

[inputs.volume]
type = "adc"
chip = "mcp3008"
bus = "spi0.0"
channel = 0
through = [
  { node = "invert" },
  { node = "range", out = [0.2, 1] },
]
```

| Need | Nodes |
|---|---|
| the other way round | [`invert`](../nodes/invert.md) |
| another travel or another feel | [`range`](../nodes/range.md), [`curve`](../nodes/curve.md) |
| the distance from the centre | [`abs`](../nodes/abs.md) |
| a threshold | [`to_on_off`](../nodes/to_on_off.md) |
| regular steps, or positions | [`steps`](../nodes/steps.md), [`to_selector`](../nodes/to_selector.md) |
| unequal zones | [`zones`](../nodes/zones.md) |
| the positions of a selector in another order | [`map`](../nodes/map.md) |
| a calculation with fixed numbers | [`sum`](../nodes/sum.md), [`diff`](../nodes/diff.md), [`avg`](../nodes/avg.md), [`mul`](../nodes/mul.md), [`min`](../nodes/min.md), [`max`](../nodes/max.md) |

- It is for every input except the devices, `midi` and `midi_din`: to change their messages, use a patch.
- The settings of the nodes are fixed values: neither a parameter, `"$name"`, nor the name of an input. To combine two controls, [use a patch](../guides/combine-controls.md).
- `as` says how the message is read. What comes out of the last node is the type of the control: `sustain` above is an `on_off`, and is connected as one.
- Every use of the control gets the result: patches, parameters, scenes, groups of buttons, tempo, `play` and `panic`. The message itself does not change for the routes that read the whole device, nor in `midiweaver monitor`.
- `deadband` and `debounce_ms` come before the nodes, `toggle` and `pickup` after them. `toggle` therefore suits any control whose result is an `on_off`, such as a pedal with a threshold, except an encoder.
- A result can go beyond the usual limits, for the next nodes in a patch to bring it back. A parameter that follows the control directly takes the nearest value that it can have.
- A selector read with a `map` has as many positions as its `in` needs: with `in = [0, 2]`, the travel has three, and the one in the middle does nothing.
- A `note` read as `unipolar` gives its velocity. After a threshold, its release only turns it off with `release = "zero"`.
- An encoder starts from the place that gives the value in use, as without nodes.

### Toggle
A button is usually on while it is down. With `toggle = true`, a `cc`, a `note`, a `switch` or any other control that gives an `on_off`, by itself or [through its nodes](#change-what-a-control-gives-through), changes at each press instead: one press turns it on, the next one off. Its release does nothing.

```toml
[inputs.hold_button]
type = "note"
source = "controller"
channel = 10
note = 40
toggle = true
```

- It starts from the value of what it changes: `default` for a parameter, off for a flow. The first press therefore always has an effect.
- Where only the presses count, `toggle` changes nothing, and each press acts: to [change scenes](setup-toml.md#changing-scenes-controls), in a [group of buttons](setup-toml.md#buttons-that-choose-selectors), and for [`play`](setup-toml.md#tempo-clock).
- Some controllers can do this by themselves, with a setting called *toggle* or *latch*. Use one or the other: with both, only every second press counts. With `toggle = true`, set the button to *momentary*.
- A light on the button does not follow: it belongs to the controller.

### Exclusive
A `cc`, a `note`, a `pitchbend`, an `aftertouch` or a `program` is also one of the messages of its device. If a route sends the whole device to a synthesizer, the synthesizer receives it too. With `exclusive = true`, only the control receives it:

```toml
[inputs.chord_knob]
type = "cc"
source = "controller"
channel = 1
cc = 17
as = "selector"
exclusive = true
```

- It is the same everywhere: in all the routes, in all the scenes, and even if nothing uses the control.
- Only this message is left out, on this channel. For a note, its release and its pressure go with it.
- For a `program`, the bank, CC 0 and 32, still passes.
- If several controls read the same message, one exclusive control is enough to leave it out. They all still receive it.
- `midiweaver monitor` still shows it.
- To leave a message out of one route only, use [`filter`](../nodes/filter.md) in its patch.

### Where it is wired
`pin` and `pins` are those of the Pi, `GPIO2`..`GPIO27`. See [Switches wired directly to the Pi](../hardware/gpio-switches.md#free-pins).

For the pins of an [MCP23017](../hardware/mcp23017.md), add these keys:

| Key | Values | Default |
|---|---|---|
| `chip` | `"mcp23017"` | required |
| `bus` | such as `"i2c-1"` | required |
| `address` | 0x20..0x27 | 0x20 |
| `interrupt` | `GPIO0`..`GPIO27` | required |
| `pin`, `pins` | `GPA0`..`GPA6`, `GPB0`..`GPB6` | required |

- All the inputs of a chip share the same `interrupt`; two chips cannot.
- The same pin cannot be used twice. A pin of the Pi cannot be one that the file also uses for SPI, I2C or a DIN socket.
- This is not checked for SPI from `spi2`, I2C from `i2c-2` and serial ports other than `ttyAMA0` and `ttyS0`: their pins depend on the Pi.

## Outputs: `[outputs.<name>]`
### type = "midi"
A MIDI device, with the same keys as a [MIDI input](#type--midi).

### type = "midi_din"
A MIDI OUT socket wired to the Pi. See [MIDI DIN output](../hardware/midi-din-out.md).

| Key | Values | Default |
|---|---|---|
| `port` | a serial port, such as `"ttyAMA0"` | `"ttyAMA0"` |

Two outputs cannot use the same port.

## Icons
Any input or output can have an `icon`, a picture for the [web page](../guides/web.md). It changes nothing in what is played.

```toml
[inputs.controller]
type = "midi"
device = "nanoKONTROL"
icon = "controller"
```

| For | Icons |
|---|---|
| a device (`midi`, `midi_din`), as an input or an output | `usb`, `midi`, `keyboard`, `controller`, `synth`, `drums`, `computer` |
| a control (the other inputs) | `knob`, `center_knob`, `button`, `selector`, `pad`, `wheel`, `encoder`, `switch`, `pedal` |

Without `icon`, the picture follows the type. An unknown icon gives a warning, and the configuration still runs.

## Panic
`panic = "<name of a switch>"`, at the top of the file, before any `[...]`. Closing this switch, or opening it if it has the node [`invert`](#change-what-a-control-gives-through), releases every note, and resets the sustain pedal, the pitch bend and the channel aftertouch.

## Live
`live = "<name of a switch>"`, at the top of the file, before any `[...]`. While this switch is on, the [web page](../guides/web.md#live-on-stage) only shows what is needed on stage, and refuses to change anything else. The engine plays the same.

```toml
live = "stage_switch"

[inputs.stage_switch]
type = "switch"
pin = "GPIO17"
```

- A toggle switch suits it best: it shows by its position whether the page is locked. With a button that comes back up, add [`toggle = true`](#toggle).
- If the page is locked while the switch is open, add the node [`invert`](#change-what-a-control-gives-through).
- Like the switch of `panic`, it must be wired to the Pi.

## Locked
`locked = true`, at the top of the file, before any `[...]`, says that the box is finished. It is for the [web page](../guides/web.md#lock-a-finished-box), which then refuses to change what is wired to the Raspberry Pi: switches, encoders, `adc` inputs and `midi_din` sockets. USB devices, and the controls of every MIDI device, can still be added and changed there.

It prevents mistakes, and is not a protection: the page can remove it, and so can a text editor. Without it, or with `locked = false`, everything can be changed. The engine ignores it.
