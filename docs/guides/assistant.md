# Get help from an assistant

**Not yet tried on a real Pi.**

An assistant such as Claude can use MidiWeaver on your Pi directly: list your devices, see what they send, write a configuration and test it. You describe what you want, and play or press when it asks you to.

It runs on your computer and reaches the Pi through SSH, with the Model Context Protocol (MCP). Nothing is opened on the network, and nothing runs on the Pi when the assistant is not connected.

## 1. Prepare SSH
From your computer, this must print the devices of the Pi **without asking for a password**. Replace `pi@raspberrypi` by your user and the name of your Pi:

```sh
ssh pi@raspberrypi midiweaver ports
```

If it asks for one, create a key with `ssh-keygen`, if you have none, and copy it to the Pi:

```sh
ssh-copy-id pi@raspberrypi
```

## 2. Declare MidiWeaver to the assistant
Choose the folder that it may use on the Pi, here `first`. It is created if it does not exist.

With Claude Code:

```sh
claude mcp add midiweaver -- ssh pi@raspberrypi midiweaver mcp first
```

Many other assistants read a JSON file with this content:

```json
{
  "mcpServers": {
    "midiweaver": {
      "command": "ssh",
      "args": ["pi@raspberrypi", "midiweaver", "mcp", "first"]
    }
  }
}
```

## 3. Ask
For example:

- "Which devices are connected, and what do my eight pads send?"
- "Make pad 1 play a major chord and pad 2 a minor one."
- "Check my potentiometers and switches, and set `deadband` and `debounce_ms`."
- "Go through the tests of docs/pi-test.md with me."

## What it can do

| Tool | Does |
|---|---|
| `ports` | lists the devices |
| `monitor` | listens for a while and reads what was received |
| `send` | sends one message |
| `status` | shows what is running, with the active scene and the devices |
| `scene` | changes the scene of what is running |
| `panic` | releases every note of what is running |
| `reload` | makes what is running read its folder again |
| `read` | reads the configuration or this documentation |
| `write` | writes a file of the configuration, then checks it |
| `apply` | writes several files at once, then reloads what is running; if something is wrong, nothing changes |
| `check` | checks the configuration |
| `try` | runs the configuration for a while and reads the log; it can send messages meanwhile |

- **It only writes in the folder you gave**, and only `hardware.toml`, `setup.toml` and the patches. Each version it replaces is kept in the subfolder `history`: to go back to one, copy it over the file. A file that you have changed since it was read is not replaced.
- `monitor` and `try` last 60 seconds at most. When `try` stops, every note is released.
- It hears nothing: tell it what you hear.
- What it reads is sent to the company that runs the assistant.
- Your instruments can sound when it uses `send` or `try`. **Do not use it during a concert.**

To play with the result, start it yourself: `midiweaver run first`. Stop it before the next test. If MidiWeaver [starts with the Pi](start-with-the-pi.md), also stop the service before a test: `sudo systemctl stop midiweaver@$USER`. To let the assistant write the configuration that the service runs, give it the folder `midiweaver`: it can then apply its changes with `apply` or `reload`, without stopping the service.

## Good to know
Without a keyboard, it can still test a configuration: the input must have `device = "Midi Through"`, a virtual port of Linux, and `try` sends the notes there.
