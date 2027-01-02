# Commands

| Command | Does |
|---|---|
| `midiweaver ports` | lists the MIDI devices, with the keys that identify them |
| `midiweaver check <folder>` | checks a configuration without running it |
| `midiweaver monitor [<folder>]` | shows what the devices send, or the inputs of a configuration |
| `midiweaver send <to> <message>` | sends one message |
| `midiweaver run <folder>` | runs a configuration until Ctrl-C |
| `midiweaver status` | shows what is running, with the active scene and the devices |
| `midiweaver scene <name>` | changes the scene of what is running |
| `midiweaver panic` | releases every note |
| `midiweaver reload` | applies the files that you changed, without stopping |
| `midiweaver latency <send to> <receive from>` | measures the time a message takes |
| `midiweaver bench [<folder>...]` | measures the time the engine takes to compute, without any device |
| `midiweaver web <folder>` | shows a configuration in the browsers of the local network |
| `midiweaver web-code` | shows the code that these browsers ask for |
| `midiweaver mcp <folder>` | lets an assistant use MidiWeaver |

A folder holds [`hardware.toml`](hardware-toml.md), [`setup.toml`](setup-toml.md) and, if needed, a `patches` folder.

## ports
*Inputs* are devices that send MIDI, *outputs* those that receive it. A device can be in both lists and have several ports. `Midi Through` is a virtual port of Linux. The DIN sockets wired to the Pi are not listed. The `usb_` lines are explained in [Devices with the same name](../hardware/usb-midi.md#devices-with-the-same-name).

## check
Prints each problem with its file, line and reason:

```text
setup.toml:3: input `knob` of patch `chord-bass` expects unipolar, but `controller` is midi
```

A line that starts with `warning:` is a probable mistake that does not prevent running.

## monitor
Shows what is received and sends nothing. Stop it with Ctrl-C, or give it a time with `--for 10`, in seconds. Of a MIDI clock, only the start is shown.

**Without a folder**, it listens to every MIDI device, also while `run` is running. Turn a knob or hit a pad:

```text
nanoKONTROL:nanoKONTROL MIDI 1  cc 16 = 90, channel 1                 { type = "cc", channel = 1, cc = 16 }
```

The part between braces names this control in [`hardware.toml`](hardware-toml.md). Copy it under `[inputs]`, with a name and the `source`:

```toml
[inputs]
reverb = { type = "cc", source = "controller", channel = 1, cc = 16 }
```

**With a folder**, it reads `hardware.toml` only and shows each input under its name, including the potentiometers, the switches and the encoders. No route is needed, so a wiring can be checked first:

```text
button      on
controller  cc 16 = 90, channel 1                 named reverb
pot         raw 512, 0.50
```

- The `source` is already in what it prints between braces. A control that has a name is shown by it.
- Stop `run` first: they cannot both use the switches, the encoders and the DIN sockets.
- When it stops, it gives advice on two settings:

```text
button: 24 changes, bounces of up to 1.8 ms, debounce_ms = 10 is enough
pot: varied by 3 in the last 5 s (raw 511 to 514), deadband = 4 is enough
```

For `deadband`, do not touch the potentiometers during the last 5 seconds. For `debounce_ms`, press each switch many times; changes less than 20 ms apart count as bounces.

For each encoder wired to the Pi, it counts the clicks each way: compare them with [those you made](../hardware/encoders.md#check).

## send
Sends one message to a port of `midiweaver ports`, given by a part of its name, or to a serial port such as `ttyAMA0` to try a [DIN output](../hardware/midi-din-out.md).

```sh
midiweaver send "USB MIDI" note 1 60 100
```

| Message | Numbers |
|---|---|
| `note` | channel, note, velocity |
| `cc` | channel, number, value |
| `program` | channel, number |
| `pitchbend` | channel, -8192..8191 |
| `aftertouch` | channel, value |

- Channels are 1..16 and the other numbers 0..127, as in the files.
- A note is released after half a second.
- To try a configuration without a keyboard, use `device = "Midi Through"` for its input and send to `"Midi Through"`, a virtual port of Linux.

## run
- It refuses to start if the configuration has errors. Its exit status is then 78, and 1 for any other problem.
- To run it each time the Pi starts, see [Start with the Pi](../guides/start-with-the-pi.md).
- A device that is missing is connected when you plug it in. When one is unplugged, its notes, its sustain pedal, its pitch bend and its aftertouch are released.
- `--log-events`, after the folder, prints what is received, from MIDI devices, potentiometers and switches, and every MIDI message sent. It also says when a control [waits for a value](../guides/pickup.md#a-knob-does-nothing). Of a MIDI clock, only the start is shown, and its [tempo](../guides/tempo.md) if `[clock]` follows it. A tempo set by a control is shown too. Leave it out when measuring latency.
- `--for 10`, after the folder, stops after 10 seconds, as Ctrl-C does. `resume` in `setup.toml` is then ignored.
- `--wait`, after the folder, waits for [`reload`](#status-scene-panic-and-reload) if the configuration has errors, instead of stopping. The system service uses it.
- From another terminal, [`status`, `scene`, `panic` and `reload`](#status-scene-panic-and-reload) see and control it.
- Ctrl-C releases the notes, then stops.

## status, scene, panic and reload
They reach the MidiWeaver that is running, whether you started it with `run` or it [started with the Pi](../guides/start-with-the-pi.md). They must be run by the same user.

`status` prints:

```text
/home/pi/midiweaver is running
scene verse, active
scene chorus
input keyboard: connected to `KeyStep:KeyStep MIDI 1`
output synth: not connected
```

- `midiweaver scene chorus` does what the button of this scene does: if the scene is already active, its [settings](../guides/scenes.md#prepare-the-synthesizer) are sent again. The buttons and knobs that change the scene keep working.
- `midiweaver panic` releases every note, like the [panic switch](hardware-toml.md#panic). `pkill -USR1 midiweaver` does the same.
- If several MidiWeavers are running, `status` shows them all, `panic` reaches them all, `scene` and `reload` refuse to choose.

`midiweaver reload` reads the folder again and goes on with it:

- The notes that are held are released, and arpeggios, envelopes and LFOs start over.
- The scene stays the same if it still exists, and the clock goes on without a new Start.
- Knobs, pots, encoders and buttons are taken where they are. What they control changes the next time they move.
- An output receives the [settings](../guides/scenes.md#prepare-the-synthesizer) that are new, and not the others.
- If you changed a device or a pin in `hardware.toml`, the devices are opened again, which stops the music for about a second. A new control of a MIDI device is not a new device.
- **If the files have errors,** they are printed, and nothing changes. This is also the case if a device cannot be opened.

Other programs can use the same socket, `<process number>.sock` in `/run/midiweaver-<user>` for the system service, or else in the folder `midiweaver` of `$XDG_RUNTIME_DIR`. Each line sent is a request in JSON, and gets one line back, with `ok` or `error`:

| Request | `ok` holds |
|---|---|
| `{"call": "state"}` | `folder`, `scene` (the active one, `null` without scenes), `scenes`, `devices`, which gives the port of each device, or `null`, and `problem`, the errors of a configuration that waits for a reload, or `null` |
| `{"call": "scene", "name": "chorus"}` | `null`, once the scene has changed |
| `{"call": "panic"}` | `null` |
| `{"call": "reload"}` | `warnings`, a list, once it is done |
| `{"call": "live"}` | `scene`; `tempo`, in beats per minute, or `null` without a clock; `stage`, the switch of [`live`](hardware-toml.md#live) while it is on, or `null`; `values`, where the controls that have moved are; `messages`, how many each MIDI device has sent; `outputs`, how many each one has received, and for a DIN socket how `late` the next message would be and how long the cable has been `busy`, in seconds |
| `{"call": "listen"}` | what has come since the last call from what other programs cannot listen to: the DIN sockets and what is wired to the Pi. A list, such as `{"input": "keyboard", "type": "cc", "channel": 1, "cc": 7, "value": 100}`, of 256 at most |
| `{"call": "log"}` | what the engine has received and sent since the last call, except the clock and the time code: `lines`, a list of 1024 at most, and `missed`, how many more there were. See below |

The first call of `listen` or `log` returns nothing: the engine notes nothing before it. Call it again about 20 times per second. Each line of `log` has:

- `at`, the time of the engine, in seconds;
- `type`: `note`, `cc`, `pitchbend`, `aftertouch`, `pressure` (the aftertouch of one key), `program`, `sysex` (its `value` is its size), `start`, `stop`, `continue`, `position`, `song`, `tune`, `reset`, and for what is wired, `adc`, `switch` and `encoder`. `loaded` says that another configuration begins;
- `channel`, `cc`, `note` and `value`, if the message has them. A note that ends has 0 as its `value`;
- `from`, the input, or `to`, the output;
- for what goes out, `follows` if it comes from the last line without `follows`, and `lost` if the device has not received it;
- `by`, why it goes out, if that is not the message that has just come: `switch` (once it no longer bounces), `delay`, `arpeggiator`, `envelope`, `lfo`, `smooth`, `scene` (with its name in `scene`), `connected`, `unplugged` or `panic`.

## web and web-code
See [See and set MidiWeaver in a browser](../guides/web.md).

- `midiweaver web <folder>` runs until Ctrl-C, next to `run`, which it needs to see the devices and what they send. It writes the files only when someone presses *Apply* in the page.
- `--port 8000`, after the folder, uses this port instead of 8080.
- `--page <folder>`, after the folder, takes the files of the page there instead of in `/usr/share/midiweaver/web`, where the package puts them.
- `midiweaver web-code` shows the code of the user who runs it, which must be the one who runs `web`. It is kept in `~/.local/state/midiweaver`, which only this user can read. `--new` makes another one: every browser has to give it.
- After a wrong code, the answer waits for a second.

## latency
Sends 1000 messages to one port and times their return on another. For [DIN sockets](../hardware/midi-din-in.md#check), give the serial port, such as `ttyAMA0`. [Build, install and test on a Pi](../pi-test.md#7-latency-and-computing-time) explains how to use it.

## bench
Plays a configuration without any device, as fast as possible, and shows how long the engine takes to react to each event. Nothing is sent. With a folder, it plays what this configuration listens to: chords on the keyboards, then every control.

```sh
midiweaver bench midiweaver
```

Without a folder, it plays 10 scenes of 50 routes, then each [node](../nodes/README.md) alone in a route. It takes about ten seconds.

| Line | What is timed |
|---|---|
| `notes` | a key pressed or released |
| `controls` | a knob, a pedal, a switch or an encoder |
| `scene changes` | a control that changes the scene |
| `clock` | a tick of the clock that the configuration follows |
| `time passing` | what goes on by itself: arpeggios, echoes, envelopes, LFOs |

`median` is the usual time. One event in a hundred takes longer than `p99`. `max` also counts the moments when Linux does something else. Stop what is running before you measure. The time in the USB cable, in Linux and in the synth is not included: see [`latency`](#latency).

## mcp
Talks to an assistant through the Model Context Protocol, on the standard input and output. [Get help from an assistant](../guides/assistant.md) explains how to connect one. It is not meant to be used by hand.

The versions 2026-07-28, 2025-11-25, 2025-06-18 and 2024-11-05 of the protocol are supported.
