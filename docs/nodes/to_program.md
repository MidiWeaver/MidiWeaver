# to_program

Turns a position into a Program Change message, to choose a sound.

**Handles** `selector`. **Gives** `midi`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `channel` | 1..16 | required | yes |

## Example
A knob that chooses one of the first 8 programs:

```toml
[inputs]
sound = { type = "selector", positions = 8 }

[outputs]
out = "midi"

[[flows]]
from = "sound"
through = [{ node = "to_program", channel = 1 }]
to = "out"
```

The knob must be a selector in `hardware.toml`, with `as = "selector"`. For one button per sound, use a [group of buttons](../reference/setup-toml.md#buttons-that-choose-selectors).

## Good to know
- Position 0 sends program 0, which many synthesizers display as 1.
- A message is sent only when the position changes.
