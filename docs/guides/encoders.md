# Use endless encoders

**Not yet tried on a real Pi.**

An endless encoder turns without stopping, so it has no position. Many MIDI controllers can make theirs send movements, "one click to the right", instead of a value. This mode is often called *relative*.

MidiWeaver then keeps the value itself, and each click moves it from where it is. The sound never jumps, even after a change of scene. The example `13-encoders` shows it.

For an encoder [wired to the Pi](../hardware/encoders.md), start at [step 4](#4-choose-how-fast-it-goes). The example is `14-wired-encoder`.

## 1. Set the controller
In the controller or its editor, choose a relative mode for the encoder. If there are several, any of them should do.

An encoder left in the usual mode, called *absolute*, sends a position from 0 to 127: declare it as a knob.

In the [web page](web.md#devices-add-a-knob-a-pedal-a-synthesizer), *Endless encoder* does steps 2 and 3 for you. Then go to [step 4](#4-choose-how-fast-it-goes): the page sets it too, under *Rotation*.

## 2. See what it sends

```sh
midiweaver monitor
```

Turn the encoder slowly by **one click to the right**, then by **one click to the left**, and note the two values. For example, `cc 20 = 65`, then `cc 20 = 63`.

## 3. Declare it
In `hardware.toml`, write these two values as `right` and `left`:

```toml
[inputs.encoder]
type = "cc"
source = "controller"
channel = 1
cc = 20
right = 65
left = 63
```

MidiWeaver deduces how the controller counts, and so understands the larger numbers it sends when you turn faster. It knows 1 and 127, 65 and 63, and 1 and 65. To reverse the direction, exchange `right` and `left`.

From here, use it as any other control, in a [route](../reference/setup-toml.md), for a [parameter](live-control.md) or to [change scenes](scenes.md#choose-how-to-change-scenes).

## 4. Choose how fast it goes
`steps` is the number of clicks from one end to the other. It is 64 by default.

- `steps = 127` gives one CC value per click, the finest setting of most sounds.
- `steps = 32` needs half as many turns as the default.

With `as = "selector"`, one click is one position: the next sound, chord or scene. There is no `steps`.

## Where it starts from

| It controls | It starts from |
|---|---|
| a CC | the last value that MidiWeaver sent for this CC, on this output and channel |
| a program | the last program sent on this channel |
| a parameter of a patch | its current value, `default` at first |
| the scene | the active scene |
| the pitch bend or the aftertouch | the last value that it sent itself |

If nothing is known, it starts from 0, from the centre if it is `bipolar`, or from the first position. **The first click can then make the sound jump.** To avoid this, give the first value with [`[[send]]`](scenes.md#prepare-the-synthesizer):

```toml
[[send]]
to = "synth"
channel = 1
cc = { 74 = 0.3 }
```

## Good to know
- It sends nothing at startup.
- At an end, further clicks do nothing, and it reacts at once in the other direction.
- It only moves the active scene. Each scene finds its own value again.
- Connected to two outputs, it moves each from its own value.
- Its values are lost when MidiWeaver stops. Only the scene can be [kept](scenes.md#start-again-after-a-power-cut).
- A value changed on the synthesizer itself is not known.
- In a [calculation with several controls](combine-controls.md), or for a program whose [bank is chosen live](../nodes/to_program.md#banks), it starts from 0. With `mul`, the first click therefore gives almost 0.
- If the whole controller is also routed to the same output, the movements pass there as ordinary CCs. To leave them out, add [`exclusive = true`](../reference/hardware-toml.md#exclusive) to the encoder.
