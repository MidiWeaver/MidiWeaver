# On/off pedals

**Not yet tried on a real Pi.**

A sustain pedal with a switch inside, such as the Yamaha FC4A or the M-Audio SP-2, goes on a free pin of the Pi, without a chip. For a pedal that moves little by little, such as the Yamaha FC3A, see [Half-damper pedals](half-damper-pedal.md).

## Parts
- 1 mono socket for a 6.35 mm jack, **with a switch**: a third lug, which touches the tip only while nothing is plugged in
- 1 resistor, 10 kΩ ([brown, black, orange, gold](README.md#resistor-colours))
- 1 resistor, 1 kΩ ([brown, black, red, gold](README.md#resistor-colours))

Each other pedal needs the same parts again, and another [free pin](gpio-switches.md#free-pins).

## Wiring
Read [Before wiring](README.md#before-wiring) first. Schematic: [PDF](../../hardware/sustain-pedal/sustain-pedal.pdf). On a [breadboard](README.md#breadboard-layouts):

![Socket for an on/off pedal on a breadboard](../../hardware/sustain-pedal/sustain-pedal-breadboard.svg)

Find the lugs of the socket with a multimeter that beeps. With a cable plugged in, the tip and the sleeve of its other end show which lugs are theirs. With nothing plugged in, the switch is the lug that beeps with the tip.

| Jack socket | Through | Pi 3, 3+, 4 and 5 |
|---|---|---|
| tip | 1 kΩ | GPIO22 (15) |
| tip | 10 kΩ | 3.3 V (1) |
| sleeve | – | GND (6) |
| switch | – | GND (6) |

The 1 kΩ resistor protects the Pi. The 10 kΩ one gives 3.3 V when the pedal opens: that of the Pi is too weak for a cable of two metres.

When everything is wired, [check it and power the Pi on](README.md#power-on): it supplies the circuit, and the pedal needs nothing else.

### Which way does the pedal work?
This circuit expects a pedal that is **closed at rest and opens when pressed**. Check yours before plugging it in: measure between the tip and the sleeve of its plug with a multimeter that beeps.

| Pedal | What to do |
|---|---|
| Yamaha FC4A | it should beep at rest, and stop while pressed: Yamaha asks for [this kind of pedal](https://faq.yamaha.com/usa/s/article/U0006915) |
| M-Audio SP-2 | it has a switch under it: choose the position where it beeps at rest |
| another one, which only beeps while pressed | remove `through` from its configuration, and leave the switch of the socket unconnected |

Once the socket is wired like this, a pedal that is pulled out while you play is the same as a released one: no note stays held.

## Configuration

```toml
[inputs.sustain]
type = "switch"
pin = "GPIO22"
icon = "pedal"
through = [{ node = "invert" }]   # closed at rest
```

[`invert`](../nodes/invert.md) makes the pedal on while it is down. `debounce_ms` works as on an [MCP23017](mcp23017.md#configuration). Your user must be in the `gpio` group (`groups`).

To send it as a sustain pedal, in `setup.toml`:

```toml
[[routes]]
from = "sustain"
use = "to_cc"
params = { cc = 64, channel = 1 }   # 66 is the sostenuto, 67 the soft pedal
to = "synth"
```

It can also do anything that a button does: [change the scene](../guides/scenes.md), start a clock, or, with [`toggle = true`](../reference/hardware-toml.md#toggle), hold something until the next press.

## Check
1. Copy the example `29-pedals`. For this pedal alone, remove `[inputs.sustain]` and `[inputs.soft]` from `hardware.toml`, and their routes from `setup.toml`. Set `device` of the keyboard and of the output.
2. Run `midiweaver monitor <folder>`. It shows the contact itself, before `invert`: `off` when you press the pedal, `on` when you release it.
3. Press it many times, then stop with Ctrl-C: the [last lines](../reference/commands.md#monitor) say whether `debounce_ms` is enough.
4. Run `midiweaver run <folder> --log-events` and press it again: its CC goes to 127 when you press, and to 0 when you release.
5. Hold the pedal down and pull the plug out: the CC goes back to 0.

## Good to know
- A pedal held down when MidiWeaver starts sends nothing until you move it.
- A half-damper pedal does not work in this socket: it never opens nor closes completely.
