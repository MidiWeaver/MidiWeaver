# See and set MidiWeaver in a browser

**Not yet tried on a real Pi.**

A web page shows what is connected to what, scene by scene, and what moves while you play. Open it on a computer, a tablet or a phone of the same network. It also changes all of it: the links, the scenes, the patches, the devices and the tempo. You can still [edit the files](../reference/setup-toml.md) by hand, in the page or elsewhere: it follows.

## 1. Start it
The page is served by another program than the one that plays: if it stops, the music goes on. It is off until you turn it on:

```sh
sudo systemctl enable --now midiweaver-web@$USER
```

It shows the folder `~/midiweaver`, and also starts [the service that plays](start-with-the-pi.md), which sees the devices for it.

To see another folder, or only for a while, run this instead and stop it with Ctrl-C. To see the devices, also run [`midiweaver run`](../reference/commands.md) with the same folder:

```sh
midiweaver web ~/examples/06-scenes
```

## 2. Open it
In the browser, open `http://<name of the Pi>.local:8080`: with the usual name, `http://raspberrypi.local:8080`. If it is not found, use the address that `hostname -I` gives on the Pi, such as `http://192.168.1.20:8080`.

The page asks for a code, once for each browser. On the Pi, this shows it:

```sh
midiweaver web-code
```

**Use it at home or on your own Wi-Fi, not on a public one.** The page has no encryption (no HTTPS), so someone on the same Wi-Fi could read the code, and then change your files, change the scene or press *Panic*. If the code is known, `midiweaver web-code --new` makes another one, and every browser has to give it.

## Setup: what is connected to what
![The devices on the left, the patches in the middle, the outputs on the right, with a cable for each link](web-setup.png)

- **On the left**, the devices and their controls. A line under a knob shows where it is, once it has moved; its value is written while it moves. A plug fills up when a button is on, or when a device sends something.
- **In the middle**, the patches of the scene, and those of every scene.
- **On the right**, what each device receives, by channel. In red, a CC that several routes move.
- **The colour of a cable** is that of the [type](../concepts.md) of what goes through it. A square plug sets a parameter.
- **The funnel** says whether a control is [taken out of the messages of its device](../reference/hardware-toml.md#exclusive).

Point at anything to see only what it is linked to, or click on it to keep that. *Switch to* starts the scene that you are looking at. On a phone, a list replaces the cables.

What you change here is written in [`setup.toml`](../reference/setup-toml.md):

- **Link two things**: drag a cable from a plug, or click on a control, then on *Link*. Only the places where it can go stay lit, and each one says what happens there: the link is added to the others, replaces one, or sets a parameter.
- **A knob to a synthesizer**: a patch must turn its value into MIDI. Drop the cable on the synthesizer, then choose the patch, such as *CC*. *Create a patch* makes one that is already linked, and opens it.
- **Remove a link**: click on its cable, or click on the patch and press the cross beside the name.
- **Set a patch for one scene**: click on it. Its parameters are there: give each one a value, or link a control to it. *Edit this patch* changes the patch itself, wherever it is used.
- **Choose with several buttons**: *Group buttons*, or link a button to a parameter that has several positions. Each button of the [group](../reference/setup-toml.md#buttons-that-choose-selectors) then picks one of them.

What is in red is still to link: the draft cannot be applied before.

## Scenes
![The panel of a scene: what starts it, what it sends, and its name](web-scenes.png)

*New scene* makes an empty one, or a copy. *Settings of* the scene, beside the tabs, opens the rest:

- **What starts it**: a button for each scene, or one control for all of them. *Find it by pressing it* saves looking for its name.
- **What it sends**: the [sound and the settings](../reference/setup-toml.md#settings-to-send-send) that the devices receive when it starts.
- **Changed elsewhere, not here**: a setting that another scene changes. If this scene does not send it too, it stays as the other one left it.

The links of *Every scene* stay active whatever the scene.

## Patches: transform what is played
![A patch with one line for each flow, the settings of a node on the right, and a few keys to try it](web-patches.png)

The first page lists the patches of the folder. Each line of a patch is one of its [flows](../reference/patch-toml.md#flows-flows): what comes in on the left, the [nodes](../nodes/README.md) that it goes through, and where it goes on the right. Its colour is that of the [type](../concepts.md) of what it carries, which can change at each node. A triangle before the name of a node means that it makes what it is named after, and a triangle after it that it reads it: ▷CC is [`to_cc`](../nodes/to_cc.md), and CC ▷ is [`from_cc`](../nodes/from_cc.md).

- **A new patch**: choose what it receives, or start from a copy. The dashed line is not finished: press *+* to see what can end it.
- **A node**: press *+* where you want it. Only those that fit there are offered. Click on one to set it, move it or remove it.
- **A value that a knob can change**: *Let it be set*, beside a setting, makes a [parameter](../reference/patch-toml.md#parameters-params) of it. In *Setup*, a control can then be linked to it, or it can have a value of its own in each scene.
- **The end of a line** says where it goes: an output, a parameter, or a [signal](../reference/patch-toml.md#signals-signals) that other lines read. Its name is set there too.
- **A new name**, of the patch or of what it has, follows in the routes. If you delete a patch, its routes go with it: the page says how many.

**Try it here**, at the bottom, plays the patch alone, as it is in the draft: press the keys, move the knobs, and read what goes through each line. Nothing is sent to the devices, and what plays goes on.

**Listen**, beside it, makes the trial heard, on the computer or the phone that shows the page: put on headphones.

- *Before* is what you play, *After* is what the patch makes of it. *One in each ear* plays both at once, before on the left and after on the right.
- *Instrument* chooses the sound, the same before and after: a bass, strings, a pad, drums on any channel... If the patch sends a program, the program decides. This browser keeps your choice, and nothing is written in your files. These sounds are made by the page, not recorded: the piano only reminds of a piano.
- The sound comes from a small synthesizer in the page. It follows the volume (CC 7 and 11), the pan (10), the modulation (1), the sustain pedal (64), the filter (74) and its resonance (71), the pitch bend and the aftertouch. Channel 10 always plays drums. Your devices sound different.
- A patch that receives no note, such as one that turns a knob into a CC, is heard on a note that is held: *Hold a note* stops it.

It is made to check a patch, not to play: the network adds a small delay, the same for both ears. With *One in each ear*, a pan is not heard. If there is no sound, look at the volume of the computer, and at the silent mode of the phone.

To use a new patch, press *Add a patch* in *Setup*. A few settings can only be changed in the file, such as a [bank](../nodes/to_program.md#banks) that another control chooses: the page shows them, and keeps them.

## Devices: add a knob, a pedal, a synthesizer
![The devices with their controls and, on the right, the settings of a knob that is moving](web-devices.png)

What this page sets is written in [`hardware.toml`](../reference/hardware-toml.md), and applies to every scene.

- **A new USB device** appears at the top as soon as it is plugged in. *Add* gives it a name.
- **A new knob or button**: *Add a knob or a button*, under its device, then move it. Its kind of message, its channel and its number are filled in, and it can then be linked in *Setup*.
- **An endless encoder**: learn it like a knob, then tick *Endless encoder* and turn it by one click each way, as it asks.
- **Something wired to the Pi**: *Add something wired* shows which pins are free, and what to wire where. If it is already wired, press it or turn it, and its pins are found.
- **To set one**, click on it: how it is [read](../reference/hardware-toml.md), what it [goes through](../reference/hardware-toml.md#change-what-a-control-gives-through), what it is linked to. What it sends, and what MidiWeaver makes of it, follow while you move it.
- **A new name** follows everywhere it is used. Before you delete something, the page says which links and routes go with it.

The engine sees the devices, hears what they send and finds the free pins: it must be [running](start-with-the-pi.md). Without it, you can still choose the pins yourself.

## Settings: tempo, startup, Panic
![The tempo and what follows it, the first scene, and what the devices receive at startup](web-settings.png)

- **Tempo**: MidiWeaver keeps it, or follows a knob or a [clock](tempo.md). Choose the devices that receive the clock, and a button that starts and stops them.
- **At startup**: the first scene, and what the devices receive before anything plays.
- **Panic**: the button that releases every note. It must be [wired to the Pi](../reference/hardware-toml.md).
- **Live**: the switch that [locks the page](#live-on-stage).

## Files: write the text yourself
![The list of the files and the text of one of them, with an error and the line where it is](web-files.png)

What the other pages fill in is written in [`hardware.toml`](../reference/hardware-toml.md), [`setup.toml`](../reference/setup-toml.md) and the [patches](../reference/patch-toml.md), and *Files* shows them as they are. What you type there is checked at once. An error says what is wrong: click on it to go to its line.

It is the same draft as in the other pages: once nothing is wrong, they show what you have written, and what they change goes into your text. Your comments and your spaces stay as they are.

## Log: what comes in and what goes out
![What a keyboard and a knob send, and under each message what the synthesizer receives](web-log.png)

*Log*, in *Setup*, shows every message as you play, the newest first. Each one that comes in is followed by what it makes MidiWeaver send: a key, then the notes of its chord. It stays open when you go to another page. In a patch, it is beside *Try it here*.

- **One device alone**: press the small button with three lines, beside its name, in *Setup* or in *Devices*. In the log, the buttons with the names of the devices add the others or leave them out.
- **What goes out later**, or by itself, says why: *by Delay*, *by Arpeggio*, *by the scene chorus*... If a message goes through several nodes that hold it back, it is the last one.
- **A knob that moves** stays on one line, with its first and its last value. The bar shows how far it went.
- **In grey**, *not sent*: the device is unplugged, or has refused the message. The ends of the notes are grey too.
- **Notes held**, at the top: those that a device has received without their end since the log was opened. If one stays there when you touch nothing, it is a stuck note.
- **Filters** leaves out some kinds of messages, or all channels but one. Nothing is lost: what you show again is there.
- **Pause** stops the list while you read it. **Copy** takes what is shown, as a text, to put it in a question or a report.

The clock, the time code and Active Sensing are left out: they never stop. Of a SysEx, only the size is shown. The page keeps about the last 500 messages, and says how many it has missed if too many come at once: the music never waits for it.

*Time* is when the engine has handled the message, on the clock of your browser. What comes in and what it sends therefore have the same one: to measure the delay of the Pi, use [`midiweaver latency`](../reference/commands.md#latency).

The log is off until someone opens it, and [on stage](#live-on-stage).

## Draft, then Apply
Nothing changes until you press *Apply*: until then, everything is a draft, and *Undo* goes back step by step. A draft with errors cannot be applied: the page shows them.

*Apply* writes the files, with their comments, and the engine goes on with them, as after a [`midiweaver reload`](../reference/commands.md#status-scene-panic-and-reload). The notes that are held are released, and if a device or a pin has changed, the music stops for about a second: [on stage](#live-on-stage), lock the page. If the engine refuses the files, the previous ones come back. The versions before each change stay in the folder `history`, beside the files.

If someone changes the same file during a draft, in an editor or from another browser, the page says so and overwrites nothing. A draft is lost when the page is closed.

## Live: on stage
![Two large buttons for the scenes, a device that is unplugged, a cable that is late, and Panic](web-live.png)

*Go live*, in *Setup* or in *Settings*, leaves only what you need while you play:

- **The scenes**, as large buttons, with what starts each one. They are those that the engine plays, not those of a draft.
- **What goes wrong**: a USB device that is unplugged, or a DIN cable that receives too much.
- **At the top**, the tempo and the load. **At the bottom**, *Panic*, which acts at once.

Every page that is open, on any screen, changes at the same time, and the Pi refuses to apply a draft or to try a patch. To leave, hold *Hold to leave* for one second, on any of these screens. A draft that you had begun is still there.

**With a switch wired to the Pi**, chosen in *Settings*, the page is locked while the switch is on, and nothing in the page can unlock it. It is the key [`live`](../reference/hardware-toml.md#live).

- It only prevents mistakes in the page. The terminal, [an assistant](assistant.md) and a text editor can still change the files.
- If the page was locked with *Go live*, restarting the Pi or the page unlocks it. A switch that is on locks it again.
- If the engine stops, the switch no longer locks the page, so that you can look at what is wrong.
- A tablet turns its screen off after a while: change that in its own settings before you play.

## Lock a finished box
Once the box is closed, click on *Raspberry Pi*, then on *Lock the box*: what is wired can no longer be changed in the page, but devices can still be plugged in. This only [prevents mistakes](../reference/hardware-toml.md#locked): the same place unlocks it.

## At the top

| | Shows |
|---|---|
| *CPU* | how busy the processor is, because of the engine, of this page and of the rest |
| *Outputs* | for a DIN socket, how full the cable is, and if messages wait for their turn; for the others, how many messages leave each second |
| *Panic* | releases every note |

The question mark opens the page of this documentation about what is on the screen. The links *Help* do the same for what they are next to: a node, a control, a setting. They open in another tab, so a draft is not lost, and need Internet on this computer or phone, not on the Pi. The site describes the latest version.

The globe chooses the language, and the moon or the sun the look. Each browser keeps its own. If yours is not in the list, [you can add it](../../CONTRIBUTING.md#translate-the-web-page).

The number beside *Devices* is how many of them are unplugged.

If the files have errors, the page shows them instead, until they are corrected: click on one to correct it in *Files*. It shows the files even before a [`midiweaver reload`](../reference/commands.md#status-scene-panic-and-reload): what plays may then be older.

## If something is wrong

| Problem | Look at |
|---|---|
| the browser finds nothing | `systemctl status midiweaver-web@$USER`, and that both are on the same network |
| *cannot use the port 8080* | another program uses it: choose another one with [`--port`](../reference/commands.md#web-and-web-code) |
| a knob is not learned | that the engine is running, and that the knob sends something, with [`midiweaver monitor`](../reference/commands.md); some controllers keep a few buttons for themselves |
| the page does not see the devices | that the engine is running, with `midiweaver status`; if you started it yourself before an update, start it again |
| the pins cannot be read | that the configuration has no error, that this user is in the group `gpio`, and that the wiring is [as in the guide](../hardware/gpio-switches.md) |
| *The engine is not running* | [`midiweaver status`](start-with-the-pi.md#every-day) |

While no page is open, it costs nothing. If the Pi has trouble keeping up, close it: a page that nobody looks at, in another tab for example, stops by itself.
