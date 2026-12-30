# to_duration

Turns a movement into a duration, for a setting such as the `time` of [`delay`](delay.md).

**Handles** `unipolar` and `on_off` (read as 0 or 1). **Gives** a `duration`. Other values pass unchanged.

## Settings

| Key | Values | Default | `"$name"` |
|---|---|---|---|
| `out` | two [durations](../reference/patch-toml.md#durations): the results for both ends of the travel, neither being 0 nor a note value | required | no |

`out = ["1s", "10ms"]` is reversed: the further the knob, the shorter the time.

## Example
A duration cannot be sent. It goes to a parameter, which a node uses:

```toml
[inputs]
keys = "midi"
knob = { type = "unipolar", optional = true }

[outputs]
out = "midi"

[params]
time = { type = "duration", default = "300ms" }

[[flows]]
from = "knob"
through = [{ node = "to_duration", out = ["10ms", "2s"] }]
to = "$time"

[[flows]]
from = "keys"
through = [{ node = "delay", time = "$time" }]
to = "out"
```

## The progression
**Equal movements multiply the duration by the same amount.** Going from 10 to 20 ms is as noticeable as going from 1 to 2 s. With equal steps in milliseconds, all the short times would be packed into the first millimetres of the travel.

| Position of the knob | `["10ms", "2s"]` | `["0.5Hz", "20Hz"]` |
|---|---|---|
| 0 | 10 ms | 0.5 Hz |
| 1/4 | 38 ms | 1.3 Hz |
| 1/2 | 141 ms | 3.2 Hz |
| 3/4 | 532 ms | 8 Hz |
| 1 | 2 s | 20 Hz |

For another progression, put a [`curve`](curve.md) before.

## Good to know
- A frequency is only another way to write a duration: `"2Hz"` is `"500ms"`.
- A movement beyond 0 or 1, for example after [`sum`](sum.md), stops at the ends of `out`.
- To choose among a few durations, or note values, use a [`selector` parameter](../reference/patch-toml.md#parameters-params) instead: `options = ["100ms", "250ms", "1s"]`.
