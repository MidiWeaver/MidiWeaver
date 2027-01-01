# Start with the Pi

**Not yet tried on a real Pi.**

MidiWeaver can start each time the Pi is powered on, without a screen, a keyboard or a login. The package installs a system service for this. It is off until you turn it on.

## 1. Put your configuration in `~/midiweaver`
The service always runs this folder. Check it first:

```sh
midiweaver check ~/midiweaver
```

To keep several configurations and choose one, make `~/midiweaver` a link to it. This only works if `~/midiweaver` is not already a folder:

```sh
ln -sfn ~/first ~/midiweaver
```

## 2. Turn the service on
Stop any `midiweaver run` that you started yourself, then:

```sh
sudo systemctl enable --now midiweaver@$USER
```

It starts at once, and from now on each time the Pi starts. It runs as your user, so it can use the same devices as you.

To go back to the current scene after a power cut, also add [`resume = true`](scenes.md#start-again-after-a-power-cut) to `setup.toml`.

## Every day

| To | Command |
|---|---|
| apply a configuration that you changed | [`midiweaver reload`](../reference/commands.md#status-scene-panic-and-reload) |
| see if it runs, its scene and its devices | `midiweaver status` |
| change the scene | `midiweaver scene <name>` |
| release every note | `midiweaver panic` |
| see why it does not run | `midiweaver status`, then `systemctl status midiweaver@$USER` |
| read its messages as they come | `journalctl -fu midiweaver@$USER` |
| stop it until the next start of the Pi | `sudo systemctl stop midiweaver@$USER` |
| no longer start it with the Pi | `sudo systemctl disable --now midiweaver@$USER`, and the same for `midiweaver-web@$USER` if you use [the web page](web.md), which starts it too |

Installing a new version of MidiWeaver restarts the services that run: the music stops for a few seconds. A `midiweaver run` of your own keeps the old version until you start it again.

**Stop the service before a test**, whether you use `midiweaver run` yourself or [an assistant](assistant.md). Otherwise two MidiWeavers run at once: notes are sent twice, and the switches are already in use. `midiweaver monitor` without a folder works alongside it.

## What it does by itself
- **A MIDI device is missing:** it starts without it, and connects it when it appears.
- **It stops because of a problem,** such as a chip that does not answer: it starts again after 2 seconds, as long as needed.
- **The configuration has an error:** it waits. `midiweaver status` shows the error. Correct it, then run `midiweaver reload`.
- **The Pi is shut down:** every note is released first.

Pulling the plug is not a clean shutdown: nothing can be sent any more, so a note may keep sounding on the synthesizer. If you can, shut the Pi down with `sudo poweroff`.
