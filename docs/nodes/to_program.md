# to_program

Turns a position into a Program Change message, to choose a sound. It can also choose the bank of the sound.

**Handles** `selector`. **Gives** `midi`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `channel` | 1..16 | required | yes |
| `bank` | a bank, or a table: see below | none: only the program is sent | yes |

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

## Banks
A program has only 128 values, so synthesizers with more sounds arrange them in banks. A bank is one number, sent as two messages, CC 0 and CC 32. There are two ways to write it:

| | Example | When the manual says |
|---|---|---|
| a pair | `bank = [63, 2]` | "MSB 63, LSB 2", or "CC 0 = 63, CC 32 = 2" |
| a number, 0..16383 | `bank = 8066` | a single number: MSB × 128 + LSB |

`bank = 63` is therefore the same as `[0, 63]`, and not `[63, 0]`. If the manual gives only an MSB, write `[63, 0]`.

**To choose the bank while playing**, give the input, or the [signal](../reference/patch-toml.md#signals-signals), that chooses it and the bank of each of its positions:

```toml
[inputs]
program = { type = "selector", positions = 128 }
bank = { type = "selector", positions = 2 }

[outputs]
out = "midi"

[[flows]]
from = "program"
through = [{ node = "to_program", channel = 1, bank = { from = "bank", options = [[63, 0], [63, 2]] } }]
to = "out"
```

`options` must have as many banks as the input has positions, 2..128. The example `11-sounds` uses this patch with buttons that each choose a bank and a program.

## Good to know
- Position 0 sends program 0, which many synthesizers display as 1.
- The messages are sent only when a position changes.
- The bank is sent before each program, even if it is the same: another route or scene may have changed it. When the input of `bank` moves, the program is sent again, because most synthesizers change their sound only when they receive it.
- Until the bank is known, the program is sent alone. Until the program is known, nothing is sent.
- A [parameter](../reference/patch-toml.md#parameters-params) that follows a control sends nothing by itself: with `bank = "$bank"`, a new bank waits for the next program.
