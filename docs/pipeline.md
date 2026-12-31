# From a key to a sound

What MidiWeaver does with each event, from the device that sends it to the synthesizer. You do not need this page to use MidiWeaver. It helps to understand why it behaves as it does, or to work on it. Read [Concepts](concepts.md) first.

## Overview

```mermaid
flowchart LR
  usb[USB MIDI] --> queue
  din[DIN socket] --> queue
  pots[Potentiometers] --> queue
  contacts[Switches and encoders] --> queue
  queue[/Queue/] --> prepare[Prepare]
  flows -- delay --> agenda[/Agenda/]
  agenda -- when due --> flows
  flows -- held notes --> arp[/Arpeggios/]
  arp -- at each step --> flows
  prepare --> scene[Choose the scene]
  scene --> flows[Run the flows]
  flows --> check[Check what comes out]
  check --> out[Send]
```

Everything after the queue is done by a single thread, the *engine*. It takes one event, finishes with it, then takes the next. Before each event, it finishes what the [agenda, the arpeggios, the envelopes and the LFOs](#time) have for an earlier time. Two events never mix, and the same events at the same times always give the same result.

## 1. Receive
Each source waits for its device on its own, and adds what it receives to the same queue:

| Source | What it adds to the queue |
|---|---|
| USB MIDI | each complete message |
| [DIN socket](hardware/midi-din-in.md) | the same, once its bytes are put back together |
| [Potentiometer](hardware/mcp3008.md) | its position, 0 to 1023, read every 2 ms, when it differs from the last one |
| Switch | each time it closes or opens, bounces included |
| [Encoder](hardware/encoders.md) wired to the Pi | each click, once its contacts have been followed through a whole step |

Active Sensing and malformed messages stop here. The queue keeps the order of arrival. It also carries what is not music: a device plugged in or unplugged, a panic, the end of the program.

## 2. Prepare
- A note on with velocity 0 becomes a note off.
- The change of a switch is taken at once, then its bounces are ignored for `debounce_ms`.
- A control with nodes in [`hardware.toml`](reference/hardware-toml.md#change-what-a-control-gives-through) goes through them, once the noise of a potentiometer has been left out. All that follows only sees the result.
- If the switch is the one named by `panic`, every note is released first.
- A control with [`toggle`](reference/hardware-toml.md#toggle) becomes a change of state at each press, and nothing at a release. Each setting or flow that reads it has its own state, which starts from its own value.
- If a button belongs to a [group](reference/setup-toml.md#buttons-that-choose-selectors), it gives its position to the group.

## 3. Choose the scene
If the event selects a [scene](guides/scenes.md), the scene changes now, and the settings of its `send` go out. The flows then run in the new scene, for the same event.

## 4. Run the flows
Routes disappear when the files are read: each becomes a list of flows, one per pair of devices, each with its own settings. The engine goes through those that the event may concern, always in the same order: those outside scenes, then those of the scenes, in the order of the files. For each flow:

1. **Settings.** If the event moves a control that a parameter follows, or changes a parameter that [another flow sets](#flows-that-set-a-parameter-or-a-signal), the nodes take the new value. Nothing is sent.
2. **Entry.** If the flow does not read this device or this control, nor a signal where the event has made something arrive, it is finished. So it is if it reads the whole device and the event belongs to an [`exclusive`](reference/hardware-toml.md#exclusive) control. Otherwise it gets its own copy of the event, converted into the [type](concepts.md#types) that it reads: CC 74 = 127 becomes 1.0.
3. **Release.** When a key goes up, the notes that it started are released directly, as they were played, or after the same delay if the flow has one. If an `arpeggiator` holds the key, it only forgets it. They do not go through the nodes, whose settings may have changed since.
4. **Nodes.** The event goes through the nodes in the order of `through`. Each may let it pass, change it, drop it, or give several. [`zones`](nodes/zones.md) remembers the last one, to only give what is new. A result goes all the way to the output before the next one starts. Four nodes interrupt the way: a [`delay`](nodes/delay.md) puts the event in the [agenda](#time), an [`arpeggiator`](nodes/arpeggiator.md) keeps the notes [for its steps](#the-arpeggios), and an [`envelope`](nodes/envelope.md) or an [`lfo`](nodes/lfo.md) only keeps [which keys are down](#the-envelopes). A flow without `from` receives no event: its `lfo` runs [by itself](#the-lfos).

The flows of the other scenes also do steps 1 and 2 for their controls, without sending. They are then up to date when their scene comes back. Encoders are the exception: they only move what is active.

Which flows an event may concern is prepared when the files are read: those that read this controller, or the whole device. A flow of another scene that has nothing to follow, such as one that only transposes the notes of a keyboard, is left out as soon as it holds nothing any more. Large configurations therefore cost little: only the routes that react count, and the tests check this by counting the flows and the held notes that an event looks at.

A flow that [calculates with several controls](guides/combine-controls.md) runs again when any of them moves, with the last value of the others. It runs once, even if the event has moved several of them.

### Flows that set a parameter or a signal
This part is about the signals that carry a value. Those that carry MIDI [work differently](#signals-that-carry-midi).

A flow that ends with [`to = "$name"`](reference/patch-toml.md#flows-that-set-a-parameter) or with such a [signal](reference/patch-toml.md#signals-that-carry-a-value) runs before all those that send, for the same event. If it reads a parameter or a signal that another flow sets, it runs after that one: the order is settled when the files are read.

```mermaid
flowchart LR
  event[Event] --> setters[Flows that set a parameter or a signal]
  setters -- parameters --> settings[Settings of the nodes]
  setters -- signals --> senders[Flows that send]
  settings --> senders
  event --> senders
```

It runs only when what it reads moves. Its result is kept, for each route. What follows depends on where it goes:

| | A parameter | A signal |
|---|---|---|
| Limited to the range of its type | yes | no |
| Its flow also runs when one of its own settings changes | yes | no, like a flow that sends |
| A new value | reaches every node that uses it | reaches the flows that read it, and makes them run |

Step 5 does not concern these flows, since nothing comes out.

**A signal is read like a device.** The flows that read it do not know what moves it. What is held through it, such as the note of a button, belongs to it. When a device is unplugged, the signals that it moved last therefore release what they hold too.

### Signals that carry MIDI
A [signal of type `midi`](reference/patch-toml.md#signals-that-carry-midi) has two faces: for the flows that go to it, it is an output; for those that read it, it is a device.

```mermaid
flowchart LR
  event[Event] --> before[Flows that go to the signal]
  before --> check[What comes out is checked, as for an output]
  check --> queue([Signal: the messages wait in a row])
  queue -- one after the other --> after[Flows that read it, steps 1 to 5]
  after --> out[Output, or another signal]
```

1. The flows that go to it run with the others, and do [step 5](#5-check-what-comes-out). The engine counts what they hold in the signal, exactly as on an output.
2. Their messages wait until every flow has run for this event. If the event also goes directly to an output, this message leaves first.
3. Each message is then an event of its own for the flows that read the signal. All this takes place at the same instant, before the next event.

**A note is released stage by stage.** When the key goes up, the first flow releases the notes that it had put in the signal, as they were played. Each release then reaches the second flow, which releases the notes that it had sent. No setting is needed to find them again, so none can be wrong, even if all of them have changed since.

**What is before the signal exists once.** An arpeggio draws its notes and a `delay` puts them in the agenda a single time, whatever the number of flows that follow.

**When a device is unplugged**, the signals that receive messages from it alone are treated as unplugged too: everything stops at once behind them. Those that other devices also reach only receive the releases of what this one held. **After a panic**, nothing remains, before or after the signals.

## 5. Check what comes out
What the other flows give is always MIDI messages. Before a message leaves:

- **Unchanged values** of a potentiometer or an encoder are dropped, and so are the variations smaller than `deadband`.
- **[Pickup](guides/pickup.md)** holds a control back until it reaches the value in use.
- **Messages without a channel**, such as the clock, go once to each output, even if several flows bring them.
- **Held notes** are counted. If two keys hold the same note, it stops with the last one.

The engine also remembers the notes, pedals, pitch bends and aftertouch that each device holds, and the last value of each CC. This is what allows it to release everything when a device is unplugged, or on a panic.

## 6. Send
The message is written as soon as it is ready, without waiting for the other flows. For a USB device, it goes straight to Linux. For a DIN socket, it waits for its turn on the cable, at about 1 ms per message, and the engine goes on. If a device is missing, what is sent to it is lost.

## An example
The example `05-live` plays chords, and a knob selects the kind of chord:

| Event | Settings | Nodes | Sent |
|---|---|---|---|
| key 60 pressed | – | `chord` gives 3 notes | notes 60, 64 and 67 on |
| the knob moves | `chord` becomes minor | not run: no flow reads the knob | nothing |
| key 72 pressed | – | `chord` gives 3 notes | notes 72, 75 and 79 on |
| key 60 released | – | not run: its own notes are released | notes 60, 64 and 67 off |

Note 64, the major third of the first chord, is released although the knob now says minor. `midiweaver run <folder> --log-events` shows this for your own configuration: `in` is step 1, `out` is step 6.

## Time
The engine sleeps until an event arrives. It wakes up by itself in five cases:

- the end of a `debounce_ms`, to check whether the switch has changed meanwhile;
- the time of an event held by a [`delay`](nodes/delay.md);
- the next step of an [arpeggio](#the-arpeggios), or the end of its note;
- the next value of an [envelope](#the-envelopes) that moves, or of an [LFO](#the-lfos);
- the next tick of the [clock that it sends](#sending-the-clock).

Everything else is the immediate result of an event.

### The agenda
When an event reaches a `delay`, the engine writes it in its agenda, with the time to resume it, and goes on. It does not wait there: other events pass meanwhile. At that time, the event leaves the agenda, goes through the nodes that are left with their settings of the moment, then through [step 5](#5-check-what-comes-out).

```mermaid
sequenceDiagram
  participant K as Keyboard
  participant E as Engine
  participant A as Agenda
  participant S as Synthesizer
  K->>E: key 60 down, at 0 ms
  E->>S: note 60 on (flow without delay)
  E->>A: note 60 on, for 300 ms
  K->>E: key 60 up, at 100 ms
  E->>A: release of key 60, for 400 ms
  A->>E: 300 ms
  E->>S: note 60 on, softer
  A->>E: 400 ms
  E->>S: note 60 off
```

- **Order.** What is due goes out before the next event of the queue. Two events due at the same time go out in the order they came.
- **Keys.** The agenda remembers the delay that each key was pressed with, and applies it to its release. Changing the time therefore changes no note already played. If a key is pressed again before its first note comes out, each press has its own release.
- **Values.** A CC, a pitch bend, a pedal or a number never comes out before the previous one of the same `delay`.
- **Late wake-ups do not add up.** With several `delay` in a flow, each counts from the time planned by the one before, not from the time it really ran.
- **Scenes.** When the scene changes, what waits for the old one is marked as out of date. Only its notes go on, and what returns to 0. The mark stays if the old scene comes back, so an old value never replaces a setting of `send`.
- **Panic and unplugged devices** remove what they concern.
- **Size.** The agenda has room for 1024 events, reserved at startup. The room for the release of a note is taken when the note comes in, so a release always fits.

### The arpeggios
An [`arpeggiator`](nodes/arpeggiator.md) has a memory: the notes that are held, the last one that it played, and the time of its next step. A note that reaches it goes no further. Playing starts from the arpeggiator itself. With steps of 100 ms:

```mermaid
sequenceDiagram
  participant K as Keyboard
  participant E as Engine
  participant P as Arpeggio
  participant S as Synthesizer
  K->>E: key 60 down, at 0 ms
  E->>P: holds 60
  P->>S: note 60 on
  K->>E: key 64 down, at 20 ms
  E->>P: holds 64
  P->>S: 50 ms: note 60 off
  P->>S: 100 ms: note 64 on
  K->>E: both keys up, at 120 ms
  E->>P: holds nothing
  P->>S: 150 ms: note 64 off
```

At each step, the engine first plans the next one, from `step` and `swing`. If the [rhythm](nodes/arpeggiator.md#rhythm) leaves this step silent, that is all. Otherwise, it:

1. makes the sequence again from the notes held at that moment, with their octaves, sorted according to `order`;
2. looks for the note that follows the last one played. It compares the notes, not their place in the sequence: this is why a change of chord does not disturb the arpeggio;
3. plans the end of the note, from `gate` and the time of the next step, silent or not;
4. sends the note through the nodes that are left, with their settings of the moment, then through [step 5](#5-check-what-comes-out). If a `delay` follows, it goes to the agenda like any other.

**The time of a step.** Without a clock that plays, it is that of the last step plus `step`: like the ticks, the steps do not drift, and those missing after an interruption are not caught up. With a clock that plays and a note value, the engine counts the ticks since Start instead, and a step is a position in ticks: every 6 ticks for `"1/16"`. It is played when this tick arrives, never before, so it stays with the drum machine even if the ticks are not regular. A step between two ticks, as with `"1/64"`, is placed from the tick before it, with the tempo of the moment.

**Swing** does not move the place of a step, only the moment when it is played. The next place is calculated from this one, so the delays never add up.

**The rhythm.** Each step has a number, counted from Start or from the first key like its place. This number alone says where the step is in the cycle of `steps`, so nothing drifts there either, and a change of `hits` counts at the next step without moving the cycle. The rhythm is worked out from `hits`, `steps` and `offset` each time: this takes no memory.

**At the same time**, the note that ends goes out first, then what leaves the agenda, then the new step. A key that arrives exactly on time is therefore heard.

**Which notes are held.** Without `hold`, a note leaves the memory with its key. With it, the note stays, marked as a key that is up. The first key pressed when all are up removes the marked notes, and so does turning `hold` off.

**Who holds the notes.** The notes of a step belong to the arpeggio, not to a key: releasing a key never cuts them. When a device is unplugged, its keys are removed; if none is left, the notes of the arpeggio are released too. When the scene changes, the keys stay known, so that their release is recognised, but they play nothing more.

Flows made from the same list of devices and going to the same output share one arpeggio. The memory of each has a fixed size, reserved at startup.

### The envelopes
When the files are read, a flow with an [`envelope`](nodes/envelope.md) is cut in two after this node:

```mermaid
flowchart LR
  keys[Keyboard] --> before[Nodes before]
  before -- key down or up --> envelope[Envelope]
  clock[Every 5 ms while it moves] --> envelope
  envelope -- 0 to 1 --> after[Nodes after]
  knob[Knob of a calculation] --> after
  after --> out[Output]
```

- **The first part** runs like any flow, but sends nothing: it tells the envelope which keys go down and up.
- **The second part** reads the envelope as a control that turns by itself. It is a flow that [calculates with several controls](guides/combine-controls.md): it keeps the last value of each, runs again when one of them moves, and only sends a message that differs from its last one.

**An envelope that sets a parameter or a signal** works in the same way, but among the [flows that do this](#flows-that-set-a-parameter-or-a-signal): its second part gives the value, and sends nothing itself. Every node that uses the parameter takes the value at once.

**All of these move together.** At each instant, the engine first calculates every parameter and every signal that an envelope or an LFO moves, then runs the flows that read them, once each. The sum of an envelope and an LFO, each in its own signal, therefore gives one message and not two.

**The value** is worked out from the time: how much of the phase has gone by, between the level where it began and the level where it goes. It is not added up from one value to the next. A late wake-up therefore changes nothing to what follows, and the values that were missed are left out. A phase begins exactly when the last one ends, and keeps the length that it had when it began.

**At the same instant**, the order is: the envelopes and the LFOs that set a parameter or a signal, with the flows that read these signals, what leaves the agenda, the steps of the arpeggios, then the envelopes and the LFOs that send. A note is therefore played with the value of its own instant, and goes out before a CC moves the sound. An arpeggio whose notes touch each other releases and presses the envelope at the same instant, which only starts a new attack.

**When it stops at once**, because of a new scene, a panic or an unplugged device, the second part runs one last time with 0. Those that set signals stop together, in one message. For a new scene, this comes before its settings are sent, and so does not replace them.

The flows made from the same list of devices and going to the same output share one envelope, like an arpeggio.

### The LFOs
A flow with an [`lfo`](nodes/lfo.md) is cut in two in the same way: the nodes that follow see a control that turns by itself. Without `from`, there is nothing before it and it turns all the time. With one, the first part tells it which keys go down and up, as for an envelope.

```mermaid
flowchart LR
  keys[Keys, if there is a from] -. start and stop .-> lfo[LFO]
  time[Every 5 ms] --> lfo
  lfo -- 0 to 1, or -1 to 1 --> after[Nodes after]
  knob[Knob of a calculation] --> after
  after --> out[Output, parameter or signal]
```

**Its place in the cycle** is the only thing that it remembers, as a number of cycles: 2.25 is a quarter of the third one. At each value, the engine works it out in one of two ways:

| | The place is |
|---|---|
| there is no `from`, the clock plays, and `period` is a note value | the ticks since Start, divided by the ticks of a cycle: 48 for `"1/2"` |
| otherwise | the last one, plus the time that has gone by divided by `period` |

A key puts it back to 0. In the first case, nothing can drift from the drum machine. In the second, a new `period` only counts for the time that comes: the movement changes speed without jumping.

**The value** then comes from this place alone: the shape, the symmetry and the phase, multiplied by the depth. If the program was late, the values that were missed are left out, and the next one is where it would have been.

**When the last key goes up**, the engine notes the next whole number of cycles. The movement goes on until this place, and stops there. For all the shapes made of lines, this is where the value is at rest, so nothing jumps.

**The ends.** Values come every 5 ms, but also exactly at the top and at the end of a cycle. The highest and the lowest points are therefore always sent, and a `square` changes on time.

**Random values** are calculated from the number of the cycle and from the place of the flow in the files. They look random, but the same events at the same times give the same result, like everything else.

**Without `from`, it never stops.** The engine therefore wakes up 200 times per second as soon as there is such an LFO in the active scene. Those of the other scenes sleep, and those with a `from` too when no key is down.

### The tempo
A tempo is kept as the duration of a beat. When an event reaches a `delay` whose time is a note value, the engine calculates how long this is at that moment, then writes the result in the agenda. What waits there is therefore a time, which a new tempo does not change.

The tempo comes from [`[clock]`](reference/setup-toml.md#tempo-clock). With `from`, the engine measures the clock of a device:

1. Each tick is an event like the others. The time that counts is the one when it leaves the queue.
2. The tempo is updated before the flows run for this tick.
3. It is the average over the last 24 ticks, a beat. An error of 3 ms on a tick changes a tempo of 120 bpm by 1 bpm at most.
4. A gap longer than 250 ms, or than 3 usual ones, is a pause. The measure starts again after it, and the tempo stays meanwhile.

The tick then goes along the flows of its device, as without `[clock]`.

A control can also set the tempo. It is read after the choice of the scene, before the flows run, like the parameters. The next tick is already planned and stays: the new tempo counts from there.

### Sending the clock
The outputs in `to` receive the clock directly. It goes through no flow:

```mermaid
flowchart LR
  own[Own ticks, 24 per beat] --> to[Outputs in to]
  play[play button] -- Start or Stop --> to
  device[Device in from] -- its clock --> to
  routes[Clock of the routes] -- dropped --x to
```

- **Its own clock** ticks as soon as MidiWeaver runs. When several things are due at the same time, the tick goes out first, then what leaves the agenda, then the steps of the arpeggios.
- **No drift.** The time of a tick is that planned for the last one, plus 1/24 of a beat. A tick sent late does not delay the next ones. After an interruption of more than one beat, the clock goes on from the present, without the missing ticks.
- **The clock of a device** is passed on at once, before the flows of its device run.
- **At the end**, Stop goes out before the notes are released, if the devices were playing.

In the core, time is always given by the caller. The tests use a simulated clock, so they are exact and do not wait.

## Real time
The engine does nothing that could make a note wait: it does not read or write files, use the network or print. This is done by others:

- `--log-events` lines are given to another thread to print. If it cannot keep up, lines are missing, never notes.
- Devices are looked for every 500 ms, and the scene to [resume](guides/scenes.md) is saved, away from the engine.
- The files are only read at startup and by `reload`, away from the engine.
- No memory is allocated or given back while playing, which could wait for another thread: `crates/checks` plays all the examples and nodes to verify it.

## In the code

| Step | Where |
|---|---|
| Receive | `crates/io`, then `devices.rs`, `pots.rs` and `contacts.rs` in `crates/engine` |
| The queue and its loop | `crates/engine/src/run.rs` |
| Prepare to check | `crates/core/src/router.rs`; which flows an event concerns in `router/readers.rs`, nodes in `node.rs`, held notes in `notes.rs` and `chains.rs`, agenda in `agenda.rs`, arpeggios in `arpeggiator.rs`, envelopes in `envelope.rs`, LFOs in `lfo.rs`, what both have in common in `motion.rs` and `keys.rs`, tempo in `tempo.rs` |
| Send | `crates/engine/src/engine.rs` |
