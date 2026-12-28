# v0 specification

## Scope
A command-line engine reading `hardware.toml` and `patch.toml`. No web UI, Lua, clock, `[controls]`, DIN or scene switching.

Three use cases (see `examples/`):
1. Merge a keyboard and a CC controller into one MIDI channel.
2. Generate MIDI events from potentiometers (MCP3008) and switches (MCP23017).
3. One-finger chords.

## Command line
- `midiweaver check <dir>`: validate the configuration, report file, line and reason.
- `midiweaver run <dir>`: run. `--log-events` prints events outside the real-time path.
- `midiweaver ports`: list MIDI ports.
- SIGUSR1 triggers panic.

An unknown key, node or input name is an error.

## hardware.toml
`[inputs.<name>]` with `type`:
- `midi`: `device`, a case-insensitive substring of the ALSA port name. Several matches: error.
- `adc`: `chip = "mcp3008"`, `bus = "spi0.0"`, `channel` 0..7, optional `deadband` (raw units, default 4).
- `switch`: `chip = "mcp23017"`, `bus = "i2c-1"`, `address` (default 0x20), `pin` GPA0..GPA6 or GPB0..GPB6, optional `debounce_ms` (default 10). Active low with internal pull-up.

`[outputs.<name>]`: `type = "midi"`, `device`.

Optional `panic = "<switch name>"` at top level.

## patch.toml
`start = "<scene>"`, then `[[scenes.<scene>.routes]]` with `from`, optional `through` (node list) and `to`. v0 accepts exactly one scene. Each route receives its own copy of each event; routes run in file order.

## Nodes
A node that does not apply to an event passes it unchanged. Only `filter` drops by choice.

| Node | Parameters | Behaviour |
|---|---|---|
| `filter` | `type` (note, cc, pitchbend, program, aftertouch), `channel`, `cc` list, `exclude` | keeps matching events (inverted by `exclude`) |
| `set_channel` | `channel` 1..16 | changes channel messages only |
| `range` | `out = [min, max]` within 0..1 | maps an adc or switch value |
| `to_cc` | `cc`, `channel` | adc or switch value to Control Change |
| `to_note` | `note`, `channel`, `velocity` (default 100) | switch closed: note on; open: note off |
| `chord` | `intervals`, e.g. `[0, 4, 7]` | one note on/off per interval; results outside 0..127 are dropped |

`range`, `to_cc` and `to_note` on a MIDI source are load errors. A route from a physical input must end with a MIDI event.

## Behaviour
- Channels are written 1..16.
- ADC value = raw / 1023. MIDI value = round(value * 127). A CC is sent only when its 7-bit value changes and the raw value moved by at least `deadband`; 0 and 127 must stay reachable.
- At startup each pot sends its position. Switches send nothing.
- Note on with velocity 0 is a note off. A generated note on has velocity 1 or more.
- Notes are reference counted per (output, channel, note): every note on is forwarded, the note off is sent only when the count reaches zero.
- A note off follows the same transformations as its note on.
- SysEx and real-time messages pass through routes without `filter`.
- Panic: note off for all tracked notes, then CC 64 = 0 and CC 123 on every used channel.
- Device unplugged: release the notes it started. Reconnect automatically.
- Invalid configuration: refuse to start with a clear message.

## Testing
`core` is tested with scenario files and a simulated clock (`tests/scenarios/`). Event keys: `note_on = [channel, note, velocity]`, `note_off = [channel, note, velocity]`, `cc = [channel, number, value]`, `adc = raw`, `switch = 0|1`. The output list must match exactly, in order.

Add property tests: no stuck note after all sources are released; all output values in range.

## Done when
The three examples run on a real Pi with no stuck note, and latency has been measured.

## To confirm with the maintainer
These details were proposed by Claude and not discussed: command names, device matching, deadband and debounce defaults, panic sequence, note counting on retrigger, `-or-later` license variant.
