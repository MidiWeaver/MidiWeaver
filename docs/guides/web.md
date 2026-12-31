# See and set MidiWeaver in a browser

**Not yet tried on a real Pi.**

A web page shows what is connected to what, scene by scene, and what moves while you play. Open it on a computer, a tablet or a phone of the same network. It also adds and sets the devices and their controls, and makes and changes the patches. For the rest, [edit the files](../reference/setup-toml.md): the page follows.

## 1. Start it
The page is served by another program than the one that plays: if it stops, the music goes on. It is off until you turn it on:

```sh
sudo systemctl enable --now midiweaver-web@$USER
```

It shows the folder `~/midiweaver`, like [the service that plays](start-with-the-pi.md). To see another folder, or only for a while, run this instead and stop it with Ctrl-C:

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

Click on a patch, then on *Edit this patch*, to change it.

## Patches: transform what is played
![A patch with one line for each flow, the settings of a node on the right, and a few keys to try it](web-patches.png)

The first page lists the patches of the folder. Each line of a patch is one of its [flows](../reference/patch-toml.md#flows-flows): what comes in on the left, the [nodes](../nodes/README.md) that it goes through, and where it goes on the right. Its colour is that of the [type](../concepts.md) of what it carries, which can change at each node.

- **A new patch**: choose what it receives, or start from a copy. The dashed line is not finished: press *+* to see what can end it.
- **A node**: press *+* where you want it. Only those that fit there are offered. Click on one to set it, move it or remove it.
- **A value that a knob can change**: *Let it be set*, beside a setting, makes a [parameter](../reference/patch-toml.md#parameters-params) of it. A route then links a control to it, or gives it a value of its own, in [`setup.toml`](../reference/setup-toml.md).
- **The end of a line** says where it goes: an output, a parameter, or a [signal](../reference/patch-toml.md#signals-signals) that other lines read. Its name is set there too.
- **A new name**, of the patch or of what it has, follows in the routes. If you delete a patch, its routes go with it: the page says how many.

**Try it here**, at the bottom, plays the patch alone, as it is in the draft: press the keys, move the knobs, and read what goes through each line. Nothing is sent to the devices, and what plays goes on.

To use a new patch, add a route in [`setup.toml`](../reference/setup-toml.md). A few settings can only be changed in the file, such as a [bank](../nodes/to_program.md#banks) that another control chooses: the page shows them, and keeps them.

## Devices: add a knob, a pedal, a synthesizer
![The devices with their controls and, on the right, the settings of a knob that is moving](web-devices.png)

What this page sets is written in [`hardware.toml`](../reference/hardware-toml.md), and applies to every scene.

- **A new USB device** appears at the top as soon as it is plugged in. *Add* gives it a name.
- **A new knob or button**: *Add a knob or a button*, under its device, then move it. Its kind of message, its channel and its number are filled in, and it can then be linked in [`setup.toml`](../reference/setup-toml.md).
- **An endless encoder**: learn it like a knob, then tick *Endless encoder* and turn it by one click each way, as it asks.
- **Something wired to the Pi**: *Add something wired* shows which pins are free, and what to wire where. If it is already wired, press it or turn it, and its pins are found.
- **To set one**, click on it: how it is [read](../reference/hardware-toml.md), what it [goes through](../reference/hardware-toml.md#change-what-a-control-gives-through), what it is linked to. What it sends, and what MidiWeaver makes of it, follow while you move it.
- **A new name** follows everywhere it is used. Before you delete something, the page says which links and routes go with it.

What comes from a DIN socket or from the pins already in use is heard through the engine, which must be running. USB devices and free pins are heard without it.

## Draft, then Apply
Nothing changes until you press *Apply*: until then, everything is a draft, and *Undo* goes back step by step. A draft with errors cannot be applied: the page shows them.

*Apply* writes the files, with their comments, and the engine goes on with them, as after a [`midiweaver reload`](../reference/commands.md#status-scene-panic-and-reload). The notes that are held are released, and if a device or a pin has changed, the music stops for about a second: do not do it on stage. If the engine refuses the files, the previous ones come back. The versions before each change stay in the folder `history`, beside the files.

If someone changes the same file during a draft, in an editor or from another browser, the page says so and overwrites nothing. A draft is lost when the page is closed.

## Lock a finished box
Once the box is closed, click on *Raspberry Pi*, then on *Lock the box*: what is wired can no longer be changed in the page, but devices can still be plugged in. This only [prevents mistakes](../reference/hardware-toml.md#locked): the same place unlocks it.

## At the top

| | Shows |
|---|---|
| *CPU* | how busy the processor is, because of the engine, of this page and of the rest |
| *Outputs* | for a DIN socket, how full the cable is, and if messages wait for their turn; for the others, how many messages leave each second |
| *Panic* | releases every note |

The number beside *Devices* is how many of them are unplugged.

If the files have errors, the page shows them instead, until they are corrected. It shows the files even before a [`midiweaver reload`](../reference/commands.md#status-scene-panic-and-reload): what plays may then be older.

## If something is wrong

| Problem | Look at |
|---|---|
| the browser finds nothing | `systemctl status midiweaver-web@$USER`, and that both are on the same network |
| *cannot use the port 8080* | another program uses it: choose another one with [`--port`](../reference/commands.md#web-and-web-code) |
| a knob is not learned | that it sends something, with [`midiweaver monitor`](../reference/commands.md); some controllers keep a few buttons for themselves |
| the pins cannot be read | that this user is in the group `gpio`, and that the wiring is [as in the guide](../hardware/gpio-switches.md) |
| *The engine is not running* | [`midiweaver status`](start-with-the-pi.md#every-day) |

While no page is open, it costs nothing. If the Pi has trouble keeping up, close it: a page that nobody looks at, in another tab for example, stops by itself.
