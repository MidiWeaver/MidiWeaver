# Avoid jumps with a knob

**Not yet tried on a real Pi.**

A knob or a fader has a position that nothing but your hand can change, while the synthesizer keeps the last value it received. When the two differ, the value jumps as soon as you touch the knob:

- the same knob sets the filter in one scene and the reverb in another;
- a scene [sends a setting](scenes.md#prepare-the-synthesizer) for the CC that the knob controls;
- two knobs control the same CC;
- MidiWeaver starts, and a potentiometer wired to the Pi sends its position at once.

## Turn pickup on
In `hardware.toml`, add `pickup = true` to the knob:

```toml
[inputs.knob]
type = "cc"
source = "controller"
channel = 1
cc = 16
pickup = true
```

The knob now sends nothing until it reaches the value in use. From then on, it works as usual. The example `12-pickup` has a knob with two uses, one per scene.

For instance, the filter is at 38 and the knob at 114. Turn the knob down: nothing happens until 38, then the filter follows.

## Which controls need it?

| Control | `pickup` |
|---|---|
| Knob or fader for a volume, a filter, an effect | yes, if you change scenes or send settings |
| Expression pedal, breath controller, modulation wheel | no: they must act at once |
| Endless encoder that sends a position | the same as a knob; or make it send [movements](encoders.md), which never jump |

It is off by default, because a knob that waits seems broken.

## A knob does nothing
It is probably waiting. Turn it slowly from one end to the other: it takes over on the way. To see the value that it waits for, use `midiweaver run <folder> --log-events`:

```
    knob: waiting for cc 74 = 38, channel 1 (now 114)
```

## Good to know
- The value in use is the last one that MidiWeaver sent for this CC, on this output and channel, wherever it came from. If it has sent none, the knob acts at once.
- **A value changed on the synthesizer itself**, by hand or by a change of sound, is not known: the knob can still jump.
- After the output is unplugged and plugged in again, only the settings sent by `send` are known.
- If you turn the knob quickly past the value, it takes over too, with a small jump.
- If a [`range`](../nodes/range.md) keeps the knob from reaching the value, it takes over at the end that is closest to it.
- It only concerns CCs sent by a knob alone. The other messages, the parameters and the [calculations with several controls](combine-controls.md) follow the knob at once.
- If the whole controller is also routed to the same output, its own CCs still pass there. To leave them out, add [`exclusive = true`](../reference/hardware-toml.md#exclusive) to the knob.
