# See the setup in a browser

**Not yet tried on a real Pi.**

A web page shows what is connected to what, scene by scene, and what moves while you play. Open it on a computer, a tablet or a phone of the same network. For now, it only shows: to change something, [edit the files](../reference/setup-toml.md), and the page follows.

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

**Use it at home or on your own Wi-Fi, not on a public one.** The page has no encryption (no HTTPS), so someone on the same Wi-Fi could read the code, and then change the scene or press *Panic*. If the code is known, `midiweaver web-code --new` makes another one, and every browser has to give it.

## What it shows
- **On the left**, the devices and their controls. A line under a knob shows where it is, once it has moved; its value is written while it moves. A plug fills up when a button is on, or when a device sends something.
- **In the middle**, the patches of the scene, and those of every scene.
- **On the right**, what each device receives, by channel. In red, a CC that several routes move.
- **The colour of a cable** is that of the [type](../concepts.md) of what goes through it. A square plug sets a parameter.
- **The funnel** says whether a control is [taken out of the messages of its device](../reference/hardware-toml.md#exclusive).

Point at anything to see only what it is linked to, or click on it to keep that. *Switch to* starts the scene that you are looking at. On a phone, a list replaces the cables.

At the top:

| | Shows |
|---|---|
| *CPU* | how busy the processor is, because of the engine, of this page and of the rest |
| *Outputs* | for a DIN socket, how full the cable is, and if messages wait for their turn; for the others, how many messages leave each second |
| *Panic* | releases every note |

If the files have errors, the page shows them instead, until they are corrected. It shows the files even before a [`midiweaver reload`](../reference/commands.md#status-scene-panic-and-reload): what plays may then be older.

## If something is wrong

| Problem | Look at |
|---|---|
| the browser finds nothing | `systemctl status midiweaver-web@$USER`, and that both are on the same network |
| *cannot use the port 8080* | another program uses it: choose another one with [`--port`](../reference/commands.md#web-and-web-code) |
| *The engine is not running* | [`midiweaver status`](start-with-the-pi.md#every-day) |

While no page is open, it costs nothing. If the Pi has trouble keeping up, close it: a page that nobody looks at, in another tab for example, stops by itself.
