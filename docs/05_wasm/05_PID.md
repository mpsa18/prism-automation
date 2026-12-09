# Free PID control loop (`prism-pid`)

`prism-pid` is a built-in compute WASM module for a single closed loop. It is
distributed **without a license gate**: the artifact reports the base compute ABI
`0.2` and `max_blocks = 0`, so Prism never looks for a
`licensing/wasm_licenses/prism-pid.license.key` and any number of PID blocks may
share one module instance.

This is the main difference from the separately licensed `prism-adrc` product:

| | `prism-pid` (this module) | `prism-adrc` |
|---|---|---|
| Price | free | paid product |
| ABI marker | `0.2` | `0.2.1` (plugin-license gate) |
| Blocks per instance without a license | unlimited | one |
| Blocks per instance with a license | unlimited | `max_blocks` from the license, or unlimited |
| Control laws | PID | TD + ESO + NLSEF (ADRC) and PID |
| Config style | same `compute.toml` block pattern | same |

Both modules run on the same `prism:compute` ABI (commands, events,
`param_tag`, hot reload, snapshot/restore), so moving a loop from PID to ADRC or
back is a configuration change, not an architectural one.

## 1. Build and install

```sh
cargo build -p compute-plugin-pid --target wasm32-wasip2 --release
```

Artifact: `target/wasm32-wasip2/release/compute_plugin_pid.wasm`.

Copy it next to the instance configuration, for example:

```text
config/
  03_wasm/02_compute/pid/00_plugin.toml
  03_wasm/02_compute/pid/10_loop.toml
plugins/pid/compute_plugin_pid.wasm
```

A signed manifest can be added by the vendor, but it is not required for the
module to run.

## 2. Minimal configuration

```toml
[[plugin]]
id   = "pid"
path = "../plugins/pid/compute_plugin_pid.wasm"

[[block]]
name      = "temperature_loop"
plugin    = "pid"
period_ms = 100

[block.config]
outputs = ["output_value", "u_raw", "mode", "fault"]

[block.config.pid]
kp = 0.8
ki = 0.05
kd = 2.0
td = 0.5
integral_min = -0.5
integral_max = 0.5

[block.config.inputs]
pv = 0
sp = 1

[[block.input]]
tag = "plc.temperature"

[[block.input]]
tag = "plc.temperature_setpoint"

[[block.output]]
tag = "plc.heater_duty"
```

`config.outputs` must list exactly as many values as there are
`[[block.output]]` bindings; the order is the binding order.

## 3. Configuration reference

All sections and fields are optional. Unknown fields are a configuration error
(typos are not silently ignored). The host accepts native TOML tables or a
legacy JSON string in `config = '...'`.

### `[block.config]`

| Key | Default | Meaning |
|---|---|---|
| `strategy` | `"pid"` | only `"pid"` is accepted (migration from `prism-adrc`); `"adrc"` is rejected |
| `enabled` | `true` | initial auto permission; later `enable`/`disable` commands |
| `release_on_disable` | `false` | while disabled, stop writing the output so a script/PLC owns the actuator |
| `diag_log` | `false` | log a compact state line every 5th tick |
| `tick_period_ms` | `100` | used only when a frame arrives with `dt_ms = 0` |
| `outputs` | `["output_value"]` | output names, in `[[block.output]]` order |

### `[block.config.pid]`

| Key | Default | Meaning |
|---|---|---|
| `kp`, `ki`, `kd` | `1`, `0`, `0` | parallel-form gains; negative values give reverse action |
| `td` | `0` | derivative filter time constant, s (`0` - no filter) |
| `integral_min`, `integral_max` | `-1`, `1` | integrator limits in output units |
| `bias` | `0` | constant output bias (steady-state feedforward) |
| `setpoint_weight` | `1` | `b` in `e_p = b*sp - pv`; `0` gives I-PD without a setpoint kick |
| `derivative_on_measurement` | `true` | `false` takes the derivative on the error |
| `max_u_step` | `0` | maximum internal output change per tick; `0` - unlimited |

The control law is:

```text
e   = sp - pv
e_p = setpoint_weight * sp - pv
u   = bias + kp*e_p + integral + kd*d_filtered + feedforward
```

The integrator accumulates `ki*e*dt` and is clamped to the integral limits.
Conditional integration freezes it while the output is held at a limit or by
the rate limiter **toward the error**.

### `[block.config.stages]`

Gain scheduling by absolute error. This is optional; all gains default to 1.

| Key | Default | Meaning |
|---|---|---|
| `mode` | `coarse_fine` | `coarse_fine` or `coarse_fine_precise` |
| `coarse` | `5` | above this error the loop is in Coarse |
| `fine` | `1` | below this error the loop enters Fine |
| `precise` | `0` | below this error the loop enters Precise; `0` disables the stage |
| `gains.coarse` | `{p=1,i=1,d=1}` | multipliers for `kp`/`ki`/`kd` |
| `gains.fine` | `{p=1,i=1,d=1}` | multipliers |
| `gains.precise` | `{p=1,i=1,d=1}` | multipliers |

Hysteresis: `Fine -> Coarse` needs `|e| > coarse`; `Precise -> Fine` needs
`|e| > fine`; `Precise -> Coarse` needs `|e| > coarse`. The mode is reported in
the `mode` output.

### `[block.config.safety]`

| Key | Default | Meaning |
|---|---|---|
| `watchdog_timeout_ms` | `5000` | PV older than this is stale |
| `safe_output` | `0` | internal output (0..1) driven by `emergency_stop` |
| `output_limit_low`, `output_limit_high` | `0`, `1` | actuator limits in internal units |
| `fault_after_bad_ticks` | `3` | consecutive bad/stale PV samples before Fault |

### `[block.config.scaling]`

| Key | Default | Meaning |
|---|---|---|
| `eu_min`, `eu_max` | `0`, `100` | `u in [0,1]` is scaled to these engineering units |

### `[block.config.pwm]`

Omit the section for a direct analog output.

| Key | Default | Meaning |
|---|---|---|
| `period_ms` | required | PWM period |
| `min_on_ms`, `min_off_ms` | `0` | minimum pulse widths; shorter pulses are skipped |

### `[block.config.channels]` and `[block.config.inputs]`

Extra channels are bound by index, exactly like ADRC loops:

```toml
[block.config.channels]
selector_mode = "max"       # max | min | avg
selector_deadband = 0.5
feedforward = [{ gain = 0.01, bias = 0.0, invert = false, action = "additive" }]
overrides = [{ engage_above = 1.0, limit_high = 0.3 }]

[block.config.inputs]
pv = 0
sp = 1
enable = [2, 3]             # all values != 0 -> enabled
manual = 4                  # finite value -> Manual
selector = [5, 6]
feedforward = [7]
overrides = [8]
```

- `selector` combines the primary PV with redundant sensors; the selected
  source is used for the PID and for the watchdog.
- `feedforward.action = "additive"` adds `gain*(value-bias)` to the output;
  `"hold"` freezes the output while the channel is active.
- `overrides` lower the upper output limit while the channel is above
  `engage_above`.

## 4. Inputs, outputs and events

Default input layout: `pv = 0`, `sp = 1`. Add `enable`, `manual`, and the extra
channel indices as above.

Output names (`[block.config] outputs`):

| Name | Meaning |
|---|---|
| `output_value`, `u` | control in EU after scaling (0..100 % by default) |
| `u_raw` | effective internal control before scaling, after limits/rate limiting |
| `p`, `i`, `d` | P/I/D contributions in internal units |
| `integral` | integrator state |
| `derivative` | filtered derivative |
| `mode` | `0` Coarse, `1` Fine, `3` Manual, `4` Fault, `5` Precise |
| `saturation` | `255` none, `0` low, `100` high |
| `fault` | `0` none, `1` sensor_fault, `2` nan_guard, `3` emergency_stop |
| `pv` | effective PV after the selector |
| `sp` | setpoint as received in the frame |
| `error` | `sp - pv` |
| `ff_total` | total additive feedforward |
| `ff_hold` | `1` while a hold channel freezes the output |
| `direct` | `1` for direct EU output, `0` for discrete PWM |
| `transition` | `1` on the tick where `mode` changed |

`fault` is a level event. Bind it to a tag's alarm section:

```toml
[[block.event]]
code     = "fault"
tag      = "plc.temperature_loop_fault"
priority = "critical"
message  = "PID {block}: {code} ({value})"
```

The event is active while the loop reports Fault and clears as soon as a tick
returns a non-fault state (after `recover`).

## 5. Commands and runtime parameters

Commands can come from `[[block.command_tag]]` (SCADA/MQTT/OPC UA/Rhai) or from
the in-process `ComputeCommandHandle` (MPC/supervisor):

| Command | Value | Effect |
|---|---|---|
| `enable` / `disable` | - | command-side permission, ANDed with the enable inputs |
| `set_manual` | 0..1 | switch to Manual and set the output |
| `set_auto` | - | leave Manual; the integrator is preloaded for a bumpless return |
| `recover` | - | leave Fault, clear the integrator and re-seed from the live PV |
| `emergency_stop` | - | Fault, drive `safety.safe_output`, reset the law |
| `set_kp`, `set_ki`, `set_kd` | number | update the base gains |
| `set_td` | s | update the derivative filter |
| `set_bias`, `set_setpoint_weight`, `set_integral_min`, `set_integral_max`, `set_max_u_step` | number | update the corresponding parameter |
| `set_derivative_on_measurement` | 0/1 | select the derivative source |

Runtime parameters use the same names as the `pid` section (`kp`, `ki`, `kd`,
`td`, `integral_min`, `integral_max`, `bias`, `setpoint_weight`, `max_u_step`,
`derivative_on_measurement`) and can be supplied as `[block.params]` or as
`[[block.param_tag]]` values. The last occurrence wins; invalid values are
ignored. This makes gain scheduling from a tag or an MPC loop possible without
reloading the module.

## 6. Behavior and safety

- **Manual mode** owns the output; `enable`/`disable` do not override it.
  While in Manual the integrator tracks the manual output, so `set_auto` does
  not cause an output jump.
- **External permission off** (all `enable` inputs non-zero required) holds the
  last output. With `release_on_disable = true` the block instead sets
  `skip_write` and zeroes its rate-limit reference, handing the actuator to
  another writer.
- **Bad/stale PV** holds the output and sets `skip_write` for the first
  `fault_after_bad_ticks - 1` samples; after that the loop latches Fault and
  raises the `fault` event. Fault is cleared only by `recover`.
- **NaN setpoint** means "no setpoint written yet": the output is 0 and the PID
  state stays cold until a finite SP arrives.
- **NaN guard** latches Fault if the calculation becomes non-finite.
- **Emergency stop** is an operator action, not a sensor fault: it drives the
  configured `safe_output` and keeps writing it while latched.

## 7. Hot reload

`apply_config` updates parameters, thresholds, scaling, channel settings and
output path without resetting the PID state. `snapshot`/`restore` carry the
integrator, derivative filter, mode, fault state, manual state, selector
hysteresis and PWM phase across a WASM artifact upgrade. A snapshot from a
different block id or with a changed output path (PWM <-> direct) is rejected;
the host then starts the block with a fresh state.

## 8. Tuning quick start

1. Start with `ki = 0`, `kd = 0`, `max_u_step = 0`.
2. Raise `kp` until the response is fast enough without sustained oscillation.
3. Add `kd` (with `td` around 1/5..1/10 of the dominant time constant) to damp
   the response. Keep the derivative on measurement (default) so setpoint steps
   do not kick.
4. Add `ki` slowly and set `integral_min`/`integral_max` to a realistic
   actuator range. If the loop winds up during startup, tighten the limits or
   lower `ki`; conditional integration is already active.
5. For a large setpoint step, use `max_u_step` (for example `0.01` = 1 % of
   full scale per tick) and/or `setpoint_weight = 0` (I-PD) to avoid a kick.
6. Add `stages` only when the process needs different aggressiveness far from
   and near the setpoint; keep the gains at 1 until the base loop is tuned.
7. Use `feedforward` for a measured disturbance (for example, a pump frequency
   feedforward into a flow loop) and `overrides` for a dynamic upper limit
   (for example, a heater interlock).
8. Verify the `fault` event and `release_on_disable` behavior on the bench
   before relying on them in production.
