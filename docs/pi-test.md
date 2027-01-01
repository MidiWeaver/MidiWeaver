# Trying MidiWeaver on a Raspberry Pi

**None of this has been tried on a Pi yet.** Note what differs from what is written here.

You need a Raspberry Pi 3, 3+, 4 or 5 with Raspberry Pi OS 64-bit (Bookworm or later), and your MIDI devices. [An assistant can guide you](guides/assistant.md) through these tests. The GPIO steps also need the parts of the [MCP3008](hardware/mcp3008.md#parts), the [MCP23017](hardware/mcp23017.md#parts) and the [encoders](hardware/encoders.md#parts).

## 1. Install
Download `midiweaver-arm64-deb` from the latest run of the [CI workflow](https://github.com/MidiWeaver/MidiWeaver/actions/workflows/ci.yml?query=branch%3Amain) (GitHub login needed), unzip it, copy it to the Pi, then:

```sh
sudo apt install ./midiweaver_*_arm64.deb
midiweaver ports
```

Every device plugged in should be listed, with its `usb_` lines. `midiweaver monitor` must show what each one sends: try a key, a knob, a pad and the wheels. Copy the examples to work on them:

```sh
cp -r /usr/share/doc/midiweaver/examples ~/examples
```

In each `hardware.toml`, set `device` to your own devices ([USB MIDI devices](hardware/usb-midi.md#configuration)). Check each folder with `midiweaver check`.

## 2. The examples
Run each with `midiweaver run <folder> --log-events`, and stop it with Ctrl-C.

| Example | Do | Expect |
|---|---|---|
| `00-passthrough` | play, turn knobs, use the pitch bend and the pedal | the synth reacts as if wired directly |
| `01-merge` | play and turn the controller's knobs at the same time | both arrive on channel 1; notes of the controller do not pass |
| `02-gpio` | turn the pot fully both ways; press and release the switch | CC 91 from 0 to 127; one note on channel 10 per press |
| `03-chord` | play single keys, then overlapping chords | major chords; a shared note stops when its last key is released |
| `04-controls` | set the CC numbers of your controller in `hardware.toml`; turn both knobs, press and release the button | CC 91 from 0 to 127; one note on channel 10 per press; programs 0 to 7 |
| `05-live` | set the CC number in `hardware.toml`; hold a key, turn the knob, press another key, release both | the held chord does not change; the new key plays the new chord; nothing keeps sounding |
| `06-scenes` | set the CC numbers of two buttons in `hardware.toml`; hold a key, press the second button, press another key, release both; press the first button | single notes, then chords, then single notes again; the held note does not change; nothing keeps sounding |
| `07-combine` | set the CC numbers of a fader and of a pedal in `hardware.toml`; move the fader, then the pedal, then both | CC 7 follows the fader alone, then the pedal lowers it; both have an effect from then on |
| `08-split` | play on both sides of middle C (60), then press the sustain pedal and turn the pitch wheel | the left hand plays an octave lower on channel 2; the pedal only holds the right hand, the wheel acts on both |
| `09-buttons` | set the CC numbers of three buttons in `hardware.toml`; press each button, then a key | a major, a seventh, then a power chord; the buttons send nothing by themselves |
| `10-settings` | set the CC numbers of two buttons in `hardware.toml`; play, press the second button, play, press the first one; then unplug the synth, plug it in again and play | each button changes the sound, the volume and the pan before the next note; the sound of the active scene is back after the synth is plugged in again |
| `10-settings`, with `resume = true` under `start` | press the second button, wait a second, unplug the Pi, start it and `run` again | it starts with `scene chorus` and the sound of this scene |
| `11-sounds` | set the CC numbers of three buttons in `hardware.toml`, and the two banks in `patches/sounds.toml`; press each button, then a key | three different sounds; the first and the third have the same program in two banks |
| `12-pickup` | set the CC numbers of a knob and two buttons in `hardware.toml`; turn the knob, press the second button, turn it from end to end and leave it far from its first position, press the first button, turn it slowly back | after each button, the knob sends nothing and `waiting for` is printed; CC 91 follows from 64, then CC 74 from its first value, without a jump |
| `13-encoders` | set two encoders to a relative mode, and their CC numbers, `right` and `left` in `hardware.toml`; turn the first one slowly, then quickly; change the scene with the second one, turn the first one, come back and turn it again | CC 74 starts near 38 and goes the right way, faster when you turn faster; CC 91 starts near 64; back in the first scene, CC 74 goes on from where it was. Report the values of `right` and `left` and the model of the controller |
| `14-wired-encoder` | follow [Check](hardware/encoders.md#check); then turn slowly, turn as fast as you can, and press the button | CC 74 starts at 38, goes the right way and stops at 0 and 127; one note on channel 10 per press |
| `15-midi-din` | with both sockets wired, play a DIN keyboard into the Pi | the synth reacts as if wired directly |
| `16-dynamics` | turn the knob to its end, then play softly and hard | all the notes have the same velocity; with the knob at 0, they follow your touch |
| `17-echo` | play short and long notes, then turn the knob while you play; stop with Ctrl-C during an echo | each note comes back softer and as long as it was held, sooner or later with the knob; nothing stays stuck, even after Ctrl-C |
| `18-synced-echo` | with `--log-events`, start the clock of a drum machine or a sequencer, then change its tempo while you play | the printed tempo is that of the device, within 1 bpm; the echo falls in time with it. Report the device and the difference |
| `19-clock` | set the drum machine to an external clock; press the button several times, turn the tempo knob, play the keyboard fast; stop with Ctrl-C while it plays | it starts and stops with the button, its speed follows the knob, and stays regular while you play; it stops at the end. Report the tempo that it displays and the one that `--log-events` prints |
| `20-arpeggiator` | switch off the arpeggiator of the keyboard; set the CC numbers of a knob and four buttons in `hardware.toml`; hold a chord with the drum machine stopped, then start it; change the chord, press the three buttons, turn the knob; press the hold button, release everything, play another chord, press it again | the arpeggio begins at once, then begins again with the drum machine and stays exactly in time with it; the order and the length of the notes follow the controls; while hold is on, it goes on without the keys and takes the next chord without a break; nothing stays stuck |
| `21-rhythms` | choose three sounds on channels 1, 2 and 3 of the synthesizer; set the CC numbers of a knob and a button in `hardware.toml`; start the drum machine, hold a chord, turn the knob from one end to the other; press the hold button and release everything, then play another chord | the bass plays 3 notes in 8 eighth notes, the chords fall between them, the high notes go from none to one on every sixteenth note; all stay in time with the drum machine; nothing stays stuck |
| `22-envelope` | choose a sound whose filter follows CC 74, and set the CC number of a knob in `hardware.toml`; play short and long notes, turn the knob; then hold a chord while the drum machine plays its bass drum; press panic in the middle of a movement | each key opens the filter, more or less according to the knob; the volume falls at each bass drum and comes back in time, without steps that you can hear; after panic, the filter and the volume are at rest |
| `23-fading-arpeggio` | hold a chord for three bars, add a key in the middle; release everything, then play again | the arpeggio becomes softer during a bar, then stays soft, also for the added key; it is loud again with the next chord |
| `24-lfo` | choose a sound whose filter follows CC 74, and set the CC number of a knob in `hardware.toml`; hold a chord, turn the knob; then press Start on the drum machine, and change its tempo | the filter opens and closes once in a second, less far when the knob is lower; after Start, once in each half note, together with the drums, also at the new tempo |
| `25-vibrato` | set the pitch bend range of the sound to 2 semitones; play short notes, a long one, then long notes tied together; move the pitch wheel; press panic during a vibrato | short notes are straight; the vibrato comes after about half a second, goes on through tied notes, and ends without a jump; after panic, the pitch is right |
| `26-moving-filter` | choose a sound whose filter follows CC 74, and set the CC number of a knob in `hardware.toml`; turn the knob, wait a few seconds, then play short and long notes; turn the knob while playing | the filter moves slowly around the position of the knob; each key opens it further for a third of a second; nothing jumps when the knob turns |
| `27-shared-arpeggio` | set the two outputs in `hardware.toml`; hold a chord, add a key, release them all; press the sustain pedal during the arpeggio | both synthesizers play the same random notes at the same time, an octave apart; they stop together, and no note stays |

### Pots and switches
With `02-gpio`, check the two default filters. First stop `run` and use [`midiweaver monitor`](reference/commands.md#monitor) on the folder: press the switch 50 times, leave the pot still for the last 5 seconds, then press Ctrl-C. Report its last lines. Then, with `run`:

- Leave the pot still for a minute, in several positions: no CC must be sent. If some are, raise `deadband`. Then turn it slowly: the CC must take every value or nearly.
- Press the switch 50 times, at different speeds: there must be exactly 50 note ons. If there are more, raise `debounce_ms`.

### Encoders
With `midiweaver monitor` on `14-wired-encoder`, for each encoder and each way of wiring it (on the Pi, on an MCP23017):

- Turn by exactly 20 clicks each way, slowly, then quickly. Report the two counts of the last lines, and the model of the encoder.
- Leave it at rest for a minute: nothing must be printed.

### DIN output
With the [socket](hardware/midi-din-out.md) wired, replace the output of `00-passthrough` and `03-chord` by `type = "midi_din"`, as in [Send to Ableton Live](guides/ableton-live.md).

- Play: the notes must arrive, with none wrong or missing.
- Move the pitch bend quickly for a few seconds while playing: nothing must keep sounding.
- Hold a chord and stop the engine with Ctrl-C: the notes must stop.

Report the model of the Pi and what the socket was connected to.

### DIN input
With the [socket](hardware/midi-din-in.md) wired:

- If you have both sockets, connect one to the other and run `midiweaver latency ttyAMA0 ttyAMA0`: all the messages must come back. Report the times. Then remove the cable.
- With `midiweaver monitor` on `15-midi-din`, play fast, use the pedal and the pitch bend, and turn on the clock of the device if it has one: nothing must be wrong or missing.
- With `midiweaver run`, hold a key and pull the cable out. Report whether `the device is off or unplugged` is printed, and the model of the device.

## 3. No stuck note
With `03-chord`, hold keys while doing each of these. No note must keep sounding.

1. Unplug the keyboard while holding a key and the pitch wheel, then plug it back: the note stops, then the keyboard works again, in tune.
2. From another terminal, `midiweaver panic`.
3. Stop the engine with Ctrl-C.

Then play two chords that share a note, such as C and G, and release both: if the shared note keeps sounding or rings differently, report the model of the synth.

With a drum machine or pads, check with `--log-events` that each note on is followed by a note off, or by a note on with velocity 0. If not, report the model.

Also start the engine with a device unplugged, then plug it in: it must be connected within a second. After unplugging and replugging the synth, new notes must play.

### Starting with the Pi
Put an example that works in `~/midiweaver` and [turn the service on](guides/start-with-the-pi.md).

1. Restart the Pi: it must play without a login. Note how long it takes.
2. `sudo pkill -KILL midiweaver`: it must play again after about 2 seconds.
3. Put a mistake in `setup.toml` and restart the service: `midiweaver status` must show the error. Correct it and run `midiweaver reload`: it must play.
4. Shut the Pi down while holding a key: the note must stop.

5. Put `06-scenes` in `~/midiweaver`, adapted to your devices, and restart the service. `midiweaver status` must show the scene and the devices, also after one is unplugged. Hold a key and run `midiweaver scene chorus`: it must change like with the button, and the note must stop when you release the key.
6. With the same example, in this order, using `midiweaver reload` each time:
   - Hold a key: the note must stop. The scene must stay, and nothing else must be heard.
   - Change a patch or a route: the change must be there at once, and a knob must go on from where it is.
   - Put a mistake in `setup.toml`: the error must be shown, and the keyboard must keep working. Correct it.
   - With a switch, a pot or a DIN socket, change its pin, its channel or its port in `hardware.toml`, then put it back: it must work again each time. Note how long the music stops.
   - With `19-clock` and a drum machine that plays: it must not stop or lose the tempo.
7. With [an assistant](guides/assistant.md) on the folder `midiweaver`, while it plays: ask it to change a patch and the setup together with `apply`. The change must be heard, and your comments must still be in the files. Then ask for a device that does not exist on the SPI bus, such as `bus = "spi1.0"`: it must be refused, the previous files must be back, and it must still play.
8. Do steps 5 and 6 again with `midiweaver run` started by hand, the service being stopped.

### The web page
With `06-scenes` in `~/midiweaver`, [turn the page on](guides/web.md) and open it on a computer and on a phone.

1. Type a wrong code, then the right one. Report the address that worked.
2. Change the scene with the buttons, then with the page: both must follow. Turn a knob: its value must follow without a visible delay.
3. Unplug a device, then plug it in again: the page must say so.
4. Put a mistake in `setup.toml`, then correct it: the page must show it within two seconds, without being loaded again.
5. Restart the engine, `sudo systemctl restart midiweaver@$USER`: the page must find it again. Restart the page, `sudo systemctl restart midiweaver-web@$USER`: the music must not stop.
6. In *Devices*, add a USB device that is not in the file, then a knob of it by moving it, and press *Apply*: the engine must go on with it. Report how long the music stopped.
7. Wire a switch to a free pin, with the Pi off, then add it with *Find its pin*. Do the same with an encoder. Report the model of the Pi and the pins found.
8. Click on a wired control and on a control of a DIN keyboard, if you have one: what they send must follow.
9. In *Patches*, copy a patch, add a node to it and play it with *Try it here* while the engine plays something else: the music must not change. Rename the copy, press *Apply*, then delete it.
10. With headphones on the computer, press *Listen* there, then *One in each ear*, and hold two keys of an arpeggio: the rhythm must be even, and both ears together. Change *Instrument* while a key is held: the sound must change at once, in both ears. Do the same on a phone. Report how late a key is heard.
11. In *Setup*, drag a cable from a knob to a patch, press *Apply* and turn the knob. Make a scene, find its button by pressing it, press *Apply*, then start it with the button.
12. In *Settings*, tap a tempo while a device receives the clock, press *Apply*: the device must follow.
13. In *Files*, on the phone too, add a comment and a mistake: the page must show the mistake and its line. Correct it and press *Apply*: the comment must be in the file.
14. Open the page on a computer and on a phone, and press *Go live* on one of them: both must show the scenes. Change the scene with a finger, press *Panic*, then unplug a device: the page must say so. Leave by holding the button. Then wire a switch, choose it for *Live* in *Settings*, press *Apply* and turn it on: both must be locked until it is off, also after a restart of the Pi.
15. Report what *CPU* shows for the engine and for the interface.

Turn both services off before the next step: `sudo systemctl disable --now midiweaver@$USER midiweaver-web@$USER`.

## 4. Latency
This measures the time a MIDI message spends in the Pi, through two virtual ports: it leaves out USB and the synth. The target is under 2 ms at p99. Run it without `--log-events`.

Create two loopback ports:

```sh
sudo modprobe -r snd_seq_dummy
```

```sh
sudo modprobe snd_seq_dummy ports=2
```

First, without the engine, for reference:

```sh
midiweaver latency "Port-0" "Port-0"
```

Then through the engine: start it in one terminal,

```sh
midiweaver run ~/examples/latency
```

and measure in another:

```sh
midiweaver latency "Port-0" "Port-1"
```

The difference between the two results is what the engine adds. Measure once on an idle Pi and once while it is busy (for instance during `apt full-upgrade`).

Then measure it with the [web page](guides/web.md): run `midiweaver web ~/examples/latency` in a third terminal, open the page and keep it in sight, and measure again. The result must be the same as without it.

The pots and switches are not measured. Pots are read every 2 ms; switches react to their interrupt.

Then measure the computing time alone. Stop the engine and any other `midiweaver`, wait for the Pi to be idle, and run this twice:

```sh
midiweaver bench
```

Report all that it prints, then do the same with your own configuration: `midiweaver bench <folder>`.

## 5. Results
For each model, please report:

| Model | Examples 00 to 08 | Stuck note | Reference p99 / max | Engine p99 / max, idle | busy | page open |
|---|---|---|---|---|---|---|
| Pi 3 | | | | | | |
| Pi 3+ | | | | | | |
| Pi 4 | | | | | | |
| Pi 5 | | | | | | |

Add the output of `midiweaver bench`, which starts with the model.

With a problem, send the output of `midiweaver ports`, of `midiweaver monitor` and of `run --log-events`, your TOML files, and `uname -r`.
