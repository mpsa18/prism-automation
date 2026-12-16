# Device Communication & Field Protocols

## Overview

Prism talks to PLCs, remote I/O, meters and sensors through **southbound
protocol directories** — every device and its tags live together in
`config/01_southbound/`:

- `modbus/`: Modbus TCP, RTU (RS-485/RS-232) and ASCII. A subdirectory is
  either a per-device master config (`[[device]]` with `[device.tcp]` or
  `[device.serial]`) or a **line** with `line.toml`; the line role chooses
  whether Prism polls (`master`) or is the device (`slave`), see §2.6;
- `s7comm/`: S7 PLCs over ISO-on-TCP (port 102). A subdirectory is either a
  per-device client config (`[device.s7]` with `host`/`port`) or a **line**
  with `line.toml` that turns Prism into an S7 server (see §3.3);
- `virtual_tags/`: computed (Rhai) and scratch-pad tags with no physical I/O;
- `alarms/`: declarative alarm rules (`04_logic/02_ALARMS.md`).

WASM device drivers (`03_wasm/01_source/`) are covered in `05_wasm/02_DEVICE_DRIVERS.md`, the OPC UA
client (`02_northbound/04_opc_client/`) in `02_communication/03_OPC_UA.md`. The chapter is a complete
field reference: every key is listed with its type, requirement and default.

Legend used in the tables: **✅ = required**, **○ = optional** (default in the
last column); *filled* means the value is additionally filled from
`defaults.toml` when omitted.

### Modular Directory Architecture

To eliminate monolithic device files, Prism decouples device connection
settings from tag definitions and allows tags to be split across multiple
arbitrary TOML files per device:

```text
config/01_southbound/
├── modbus/
│   ├── defaults.toml            # Protocol-wide defaults (see §1.4)
│   ├── io_controller/           # One folder per device (TCP)
│   │   ├── plc.toml             # [[device]] + [device.tcp]
│   │   ├── control.toml         # [[device.tag]] files, split by purpose
│   │   └── telemetry.toml
│   ├── flow_meter/              # RTU device on RS-485
│   ├── energy_meter/            # ASCII device
│   ├── oil_bus/                 # Line: explicit role/transport
│   │   ├── line.toml            # [line] role = "slave", transport, endpoint
│   │   └── devices.toml         # [[device]] map served by Prism (§2.6)
├── s7comm/
│   ├── defaults.toml
│   ├── plc_s7/plc.toml          # [[device]] + [device.s7] + [[device.tag]] (client)
│   └── prism_cpu/               # Line: Prism answers S7 clients
│       ├── line.toml            # [line] role = "server", listen, pdu_size
│       └── devices.toml         # [[device]] map served by Prism (§3.3)
├── opcua/
│   └── lab_instrument/meter.toml # [[device]] + [device.opcua] + node ids (03_OPC_UA.md)
└── virtual_tags/
    ├── defaults.toml            # Evaluation interval & type defaults
    └── calculations.toml        # Single-file device (also supported)
```

### File-Merging Rules & Resolution Semantics

When a protocol directory is loaded (`config/01_southbound/01_modbus/`, `s7comm/`,
`virtual_tags/`):

1. **Defaults loading.** `defaults.toml` in the protocol directory defines the
   defaults of **that directory's devices** (§1.4).
2. **Device directory discovery.** Each subdirectory is one device, unless it
   contains `line.toml` — then it is a **line**, loaded by the line loader
   (§2.6), and never treated as a device module:
   - all `*.toml` files inside it (recursively, sorted by path) are gathered;
     directory symlinks are followed but cycle-safe (a loop is skipped);
   - connection tables and `[[device.tag]]` arrays are merged across the files
     in declaration order.
3. **Automatic identity resolution.** An omitted `name` defaults to the
   directory name; an omitted `protocol` — to the protocol directory
   (`modbus`, `s7comm`, `virtual`, or `wasm` in `03_wasm/01_source`).
4. **Standalone files** directly in a protocol directory (e.g.
   `virtual_tags/calculations.toml`) are parsed with the same rules.
5. The same layout and merging rules apply to every protocol.

The filtration stand used throughout this documentation has one Modbus TCP
controller (`io_controller`) plus the serial/S7 devices added in this chapter:

| Tag | Register | Address | Type | Unit | Access | Purpose |
|---|---|---|---|---|---|---|
| `io_controller.pressure_in` | input | 100 | word | Pa | ro | Filter inlet pressure |
| `io_controller.pressure_out` | input | 102 | word | Pa | ro | Filter outlet pressure |
| `io_controller.temperature` | input | 200 | word | C | ro | Liquid temperature in the loop |
| `io_controller.flow` | holding | 300 | word | l/h | ro | Flow meter reading |
| `io_controller.flow_sp` | holding | 302 | word | l/h | rw | Flow setpoint (operator / SCADA) |
| `io_controller.pump_speed` | holding | 304 | word | Hz | rw | Pump inverter frequency |
| `io_controller.tank_temperature` | holding | 500 | word | C | ro | Tank temperature |
| `io_controller.tank_temp_sp` | holding | 502 | word | C | rw | Tank temperature setpoint |
| `io_controller.tank_level` | holding | 504 | word | m | ro | Tank level (weighing scale) |
| `io_controller.valve_open` | coil | 600 | bool | – | rw | Filter loop isolation valve |
| `io_controller.pump_run` | coil | 608 | bool | – | rw | Main pump start/stop |
| `io_controller.heater_run` | coil | 610 | bool | – | rw | Tank heater (PWM output) |

---

## 1. Common Device & Tag Schema

The tables below apply to **every** protocol; protocol sections (§2, §3, §4)
add only their transport-specific parts.

### 1.1 `[[device]]`

| Field | Type | Required | Semantics |
|---|---|---|---|
| `name` | string | ✅ | Device id: non-empty, unique across the whole instance; `device.tag` ids are built from it |
| `protocol` | string | ○ | `modbus`, `s7comm`, `opcua`, `virtual`, `wasm`; inferred from the directory, or `modbus` when a `transport` is present, otherwise `virtual` |
| `transport` | `"tcp"` \| `"rtu"` \| `"ascii"` | ✅ for Modbus | Selects the Modbus transport; S7/virtual/WASM devices must not set it |
| `reconnect` | table | ○ | Retry/backoff policy (§1.5); filled from `[defaults.reconnect]` |
| `word_order` | `"be"` \| `"le"` | ○, be | Multi-register word order for the whole device; cascades into tags (§1.3) |
| `byte_order` | `"be"` \| `"le"` | ○, be | Byte order inside each 16-bit word; cascades into tags |
| `poll_interval_ms` | integer | ○, 500 | Pause between successful polling cycles; `0` is invalid; filled from `[defaults.device]` |
| `timeout_ms` | integer | ○, 2000 | Budget for connect, for one wire request/wave of a read cycle (a block read is one request; parallel TCP sessions start in one wave), for every write and for disconnect; `0` is invalid; filled from `[defaults.device]` |
| `watchdog` | table | ○ | Poller stall supervision (§1.6) |
| `retentive` | boolean | ○ | Default `retentive` policy for every tag of this device in the local `[retain]` state file; an explicit tag value wins, the global `[retain] default` sits below it |
| `failover` | table | ○ | **Reserved**: `target` / `fail_value` / `restore_value` are parsed but not acted upon yet |
| `[[device.tag]]` | array | ○ | The device's tags (alias: top-level `[[tag]]`) |
| `[device.tcp]` | table | ✅ for `transport = "tcp"` | §2.1 |
| `[device.serial]` | table | ✅ for `transport = "rtu"`/`"ascii"` | §2.2 |
| `[device.s7]` | table | ✅ for `protocol = "s7comm"` | §3 |

`poll_interval_ms` is a **pause after a successful cycle**, not a fixed-rate
deadline: the full cycle is the device read + publishing/processing + the
pause. A cycle longer than the configured period with a short read means the
runtime/publish path, not the device. `prism-dbg` shows this breakdown as
`CYCLE`, `READ` and `LAG P99` in `DIAGNOSTICS → DEVICES`.

For high-rate sources (encoders, fast meters), give the device its own small
tag set and its own `poll_interval_ms` instead of sharing a large scan. If the
source closes a control loop or needs hard timing, keep the fast loop in a
PLC/drive or a dedicated RT daemon and let Prism consume the computed
position/speed.

### 1.2 `[[device.tag]]`

| Field                      | Type                                                   | Required           | Semantics                                                                                              |
| -------------------------- | ------------------------------------------------------ | ------------------ | ------------------------------------------------------------------------------------------------------ |
| `name`                     | string                                                 | ✅                  | Non-empty, unique within the device; the full tag id is `device.tag`                                   |
| `description`              | string                                                 | ○                  | Human-readable text; published by MQTT payload templates when enabled                                  |
| `address`                  | integer                                                | ✅ Modbus           | Register/coil address; 4xxxx/3xxxx/1xxxx conventions are normalized (§1.3)                             |
| `register`                 | `"holding"`/`"input"`/`"discrete"`/<br>`"coil"`        | ○, holding         | Modbus table: holding (FC3/FC16), input (FC4), discrete (FC2), coil (FC1/FC5)                          |
| `data_type`                | `bool`/`word`/`dword`/`int`/<br>`dint`/`real`/`string` | ✅ physical devices | Value encoding; aliases: `uint16`, `uint32`, `int16`, `int32`, `str`. `real` is the industrial wire type (Modbus/S7/OPC); virtual tags use `float` (`bool`/`int`/`float`/`string`), which is the same f32 without the protocol flavour |
| `unit`                     | string                                                 | ○                  | Engineering unit, published with telemetry                                                             |
| `access`                   | `"ro"`/`"rw"`/`"wo"`                                   | ○, ro              | `rw` enables writes; `wo` tags are not polled at all                                                   |
| `scale`                    | number                                                 | ○, 1.0             | `eng = raw × scale + offset` on reads; reverse on writes. `0` allowed only for `ro`                    |
| `offset`                   | number                                                 | ○, 0.0             | See `scale`                                                                                            |
| `eng_max`, `raw_max`       | number                                                 | ○                  | When both are set (>0) and `scale` is omitted (`1.0`), `scale = eng_max / raw_max` is computed at load |
| `min`, `max`                | number                                                 | ○                  | Engineering limits for **writes** only (MQTT/OPC/debug commands); reads are unaffected                 |
| `retentive`                 | boolean                                                | ○                  | Keep the last value across a restart. Local `[retain]` file: tag / `[defaults.tag]` > device > `[retain] default` > protocol. SQL bridge: explicit tag / `[defaults.tag]` > protocol. Physical writable commands default to `false` (field is truth); virtual/UI tags default to `true`. See `03_APP_CONFIG.md` § `[retain]` and `02_MQTT.md` §7 |
| `word_order`               | `"be"`/`"le"`                                          | ○, be              | Overrides the device value for this tag (Dword/Dint/Real)                                              |
| `byte_order`               | `"be"`/`"le"`                                          | ○, be              | Overrides the device value for this tag                                                                |
| `byte_permutation`         | `[0..3; 4]`                                           | ○                  | Explicit 4-byte order for 32-bit Modbus values: canonical big-endian byte indices in wire order, e.g. `[2, 3, 0, 1]` = CDAB. Overrides `word_order`/`byte_order`; per-tag only |
| `byte_len`                 | integer                                                | ○, 32              | String length in bytes (`data_type = "string"`): the poller reads `ceil(byte_len/2)` registers         |
| `string_format`            | `"s7"` \| `"raw"`                                      | ○                  | S7 strings only (§3.2); `raw` (aliases `chars`, `bytes`) = CHAR array                                  |
| `mirror_to`                | string                                                 | ○                  | After every Good read the value is queued to `"device.tag"` (×`mirror_scale`)                          |
| `mirror_scale`             | number                                                 | ○, 1.0             | Multiplier for `mirror_to` (numeric tags)                                                              |
| `fail`                     | table                                                  | ○                  | Per-tag failure policy (§1.3); filled from `[defaults.tag.fail]`                                       |
| `expression`               | string                                                 | ○                  | Rhai expression — tags of virtual devices only (§4)                                                    |
| `script_func`              | string                                                 | ○                  | Rhai function name — tags of virtual devices only (§4)                                                 |
| `initial_value`            | number                                                 | ○                  | Start value of a scratch-pad tag in a virtual device before the first evaluation                       |
| `node_id`, `namespace_uri` | string                                                 | ○                  | OPC UA client tags only (03_OPC_UA.md); forbidden for Modbus                                           |
| `s7`                       | table                                                  | ✅ for S7 tags      | S7 address (§3.2); forbidden for Modbus                                                                |

Integer fields (`address`, `unit_id`, `baud_rate`, `port`, `byte_len`, `min`/`max`, …)
accept TOML 1.0 literals: decimal `24`, hexadecimal `0x18`, binary `0b11000`,
octal `0o30`, with optional `_` separators (`0x00_18`). String write payloads
(MQTT, scripts) use the same notation: `0x32` = `50`.

### 1.3 Value pipeline

**Address normalization** (Modbus): the wire address is `address − base`, where
the base applies only when the configured address is ≥ base:

| `register`             | Base  | Example                                |
| ---------------------- | ----- | -------------------------------------- |
| `holding` (or omitted) | 40001 | `40100 → 99`, `40001 → 0`; below the base the value is an already-raw wire address: `100 → 100` (the same register as `40101`) |
| `input`                | 30001 | `30001 → 0`, `30050 → 49`              |
| `discrete`             | 10001 | `10002 → 1`                            |
| `coil`                 | –     | used as is                             |

**Word / byte order** (default `be`/`be`):

- `word_order` swaps the 16-bit words of `dword`/`dint`/`real`;
- `byte_order` swaps the two bytes inside each 16-bit word (also inside every
  word of multi-word values and inside strings);
- `bool` ignores both; strings use `byte_order` only.

**Explicit 32-bit permutation.** `byte_permutation = [2, 3, 0, 1]` names the
canonical big-endian bytes (`A B C D`) in wire order and overrides both flags
for `dword`/`dint`/`real`. Any permutation of `[0, 1, 2, 3]` is accepted, so a
device with an unusual layout can be described without changing the driver.
The four conventional layouts are `[0,1,2,3]` (ABCD), `[2,3,0,1]` (CDAB),
`[1,0,3,2]` (BADC) and `[3,2,1,0]` (DCBA). The field is per-tag and does not
cascade from device/defaults.

The effective order of a tag is resolved in this precedence:
`tag` → `device` → `[device.tcp]`/`[device.serial]` → `[defaults.device]` →
`[defaults.tcp]`/`[defaults.rtu]`/`[defaults.ascii]` → `[defaults.tag]`.

**Bool:** `scale` must stay `1.0` and `offset` `0.0`; any non-zero register
reads as 1; writes accept only `0`/`1` (`0xFF00`/`0x0000` on the wire).

**Strings (Modbus):** read `ceil(byte_len/2)` registers, decode with
`byte_order`, cut at the first NUL and trim trailing spaces; writes are allowed
only to `holding` registers, pad with NUL and truncate to `byte_len`
(2 bytes per register, non-even length padded).

**Numeric writes** are validated before I/O: the raw value must be finite,
integral for integer types, inside the type range (`word` 0…65535,
`int` −32768…32767, …), inside the tag `min`/`max`; `real` must fit `f32`.
Scaled tags are quantized with rounding.

**Failure policy (`[device.tag.fail]`):**

| Field | Type | Default | Semantics |
|---|---|---|---|
| `fail_strategy` | `"last_known"` \| `"preset"` \| `"nan"` \| `"alarm"` | `last_known` | `last_known`: keep the last good value, quality Bad. `preset`: substitute `safe_value` (quality Uncertain) and write it to `preset_target`. `nan`: publish no data (NaN, quality Bad) — consumers must not act on a stale value. `alarm`: quality Bad plus a synthetic alarm in the reserved slot |
| `fail_message` | string | "Undefined tag communication error: {tag}…" | Published with the failure (`{tag}` is **not** substituted — unlike alarm rules) |
| `safe_value` | string | – | Value for `preset` (numeric text; `true`/`false` are accepted for bool tags) |
| `preset_target` | string | – | `"device.tag"` receiving `safe_value` (or `"0"`) on failure |

A directory-wide default for every tag is set in `[defaults.tag.fail]` (§1.4).

The strategies act on every `Bad` sample of a **polled** device: a failed
read, a connect failure while the controller is offline, or "no data" from a
WASM plugin. They do not apply to `wo` tags (never polled) or to virtual-tag
evaluation errors (the last value is kept with `Bad` quality). An unparsable
`safe_value` (e.g. text on a numeric tag) disables the substitution, which
falls back to the `last_known` behavior.

On the first Good value the failure state clears (quality returns to Good, the
synthetic alarm resets).

**Initial value (`initial_value`):** a writable tag (`rw`/`wo`) with an
`initial_value` receives it every time its device comes **online** — the first
data after connect or a recovery after an outage (at backend start the
equipment may still be off). Physical protocols queue a device write (sent on
the next poll cycle); virtual and WASM device tags are applied host-side.
`[defaults.tag].initial_value` fills tags that do not define their own. Init
runs before the `on_device_online` scripts
([`04_logic/01_RHAI.md`](../04_logic/01_RHAI.md) §3.1), so a hook can
override it. `ro` and string tags are skipped. The TOML literal `nan` means
"no value yet": host-side tags are seeded with NaN, while the preset of a
physical protocol is skipped — a register cannot carry NaN.

**`mirror_to`:** after a successful read with Good quality the (engineered)
value is queued to the target tag's device; string values are copied verbatim,
`mirror_scale` is applied to numbers only. A missing target or a target without
`device.tag` form is ignored.

### 1.4 `[defaults]` — per-protocol defaults

`defaults.toml` of a protocol directory applies to **that directory's devices**
and is applied before validation, so defaults may legally fill required fields
(like `[defaults.tcp].ip`).

| Section | Fields | Applies to |
|---|---|---|
| `[defaults.device]` | `poll_interval_ms`, `timeout_ms`, `word_order`, `byte_order` | every device of the group (omitted values only) |
| `[defaults.reconnect]` | whole retry table | every device without its own `[device.reconnect]` |
| `[defaults.tcp]` | `ip`, `port`, `word_order`, `byte_order` | `[device.tcp]` sections of the group |
| `[defaults.rtu]` | `unit_id`, `baud_rate`, `data_bits`, `stop_bits`, `parity` | `[device.serial]` of `transport = "rtu"` devices |
| `[defaults.ascii]` | same fields | `[device.serial]` of `transport = "ascii"` devices |
| `[defaults.tag]` | `word_order`, `byte_order`, `fail`, `initial_value` | tags without their own values |
| `[defaults.tag.fail]` | the fail table | tags without their own `[device.tag.fail]` |
| directory-local defaults file | the same sections + `devices` selector | devices named in `devices` (all devices of the directory when the selector is absent); file name is `defaults.toml` or a numbered alias like `00_defaults.toml`; used by device subdirectories and WASM source modules (`03_wasm/01_source/<module>/`) |
| virtual tags | `[defaults] eval_interval_ms`, `data_type`, `unit` | `virtual_tags/defaults.toml` only (§4) |

Notes:

- scalar options whose Rust default is a real value (`poll_interval_ms` 500,
  `timeout_ms` 2000, `port` 502, `unit_id` “unspecified”) are replaced by the
  defaults only when still at the Rust default — a literal `500`/`2000` in the
  device is indistinguishable from an omitted value;
- arrays/`Option` fields (`ip`, `baud_rate`, `parity`, orders, `fail`,
  `initial_value`) are filled only when absent;
- editing a file of one device module is applied on the fly: only the pollers
  of that module restart, and their last values, quality and alarms survive
  ([`04_logic/01_RHAI.md`](../04_logic/01_RHAI.md) §6). A changed tag list, a
  new device or a removed device is applied as a generation swap (`a`): only
  the pollers of the affected devices restart, the other devices keep polling
  through the swap, and their values, quality and alarms survive.

### 1.5 Reconnect & retry (`[device.reconnect]`, `[defaults.reconnect]`)

| Field | Type | Default | Semantics |
|---|---|---|---|
| `count` | `"infinite"` \| integer 0…255 | `infinite` | Consecutive session attempts before the poller loop ends (`0` = never connect) |
| `strategy` | `"stop"` \| `"sleep_then_reset"` \| `"hold_infinite"` | `hold_infinite` | `stop` ends the loop after a failed connect; the other two keep retrying. *`sleep_then_reset` currently behaves like `hold_infinite`* |
| `backoff` | `"none"` \| `"linear"` \| `"exponential"` | `none` | Delay multiplier by attempt number: 1 / attempt / 2^(attempt−1) |
| `base_delay_ms` | integer | 1000 | Base reconnect delay |
| `max_delay_ms` | integer | 30000 | Upper bound of the reconnect delay |

Practical semantics: the attempt counter grows after every failed connect or
failed read session and resets after a fully successful cycle; the delay before
attempt *n* is `min(base × factor, max)`, at least 1 ms; without a `reconnect`
section the delay is a fixed 1000 ms. A break out of the loop (`count`
exhausted, `strategy = "stop"`) stops the *poller task*, but the supervisor
restarts it after ~2 s — a permanently dead device keeps being retried.

### 1.6 Watchdog (`[device.watchdog]`)

| Field | Type | Default | Semantics |
|---|---|---|---|
| `enabled` | bool | true | `false` disables the stall check (the supervisor still restarts a panicked/crashed poller) |
| `timeout_ms` | integer | – | Stall threshold; `0`/absent = auto: `(timeout_ms × max(tags, 1) + poll_interval_ms) × 2`, at least 30 000 ms |

On trip the poller task is aborted, all device tags are set Bad and the poller
restarts after 2 s.

### 1.7 Device status

| Status | Transition |
|---|---|
| `error` | immediately after a failed connect (all tags get a Bad sample) |
| `offline` | initial state of a physical device; and after **2** consecutive failed read cycles |
| `online` | after the first fully successful read cycle (a device with no readable tags — right after connect) |

Events are emitted only on changes. Tag quality is derived from the sample
status: Good / Uncertain / Bad.

On every transition to `online` (the first connect and each recovery) the core
runs the `on_device_online(device)` Rhai hooks — the way to re-apply
initialisation writes for equipment that was powered off at backend start
(see [`04_logic/01_RHAI.md`](../04_logic/01_RHAI.md) §3.1).

---

## 2. Modbus (`config/01_southbound/01_modbus/`)

### 2.1 TCP devices — `[device.tcp]`

```toml
[[device]]
name      = "io_controller"
protocol  = "modbus"
transport = "tcp"

[device.tcp]
ip      = "127.0.0.1"
port    = 502
unit_id = 1

[[device.tag]]
name        = "flow"
address     = 300
register    = "holding"
data_type   = "word"
unit        = "l/h"
access      = "ro"
description = "Flow meter reading"
```

| Field | Type | Required | Default | Semantics |
|---|---|---|---|---|
| `ip` | string | ✅ (or `[defaults.tcp].ip`) | – | IPv4 address; digits and dots only |
| `port` | u16 | ○ | 502 | TCP port; `0` invalid |
| `unit_id` | u8 | ○ | 1 | Modbus slave address |
| `connections` | 1…16 | ○ | 1 | TCP sessions used to overlap the independent block reads of one scan; `1` keeps one request at a time. A device that accepts only one client stays on the default |
| `word_order`, `byte_order` | `"be"`/`"le"` | ○ | – | Fallback orders for the tags of this device (§1.3) |

### 2.2 Serial RTU — `[device.serial]`

```toml
[[device]]
name      = "flow_meter"
protocol  = "modbus"
transport = "rtu"

[device.serial]
serial_port = "COM10"     # Linux: "/dev/ttyUSB0" or /dev/serial/by-id/…
unit_id     = 2
baud_rate   = 19200
parity      = "even"
data_bits   = 8
stop_bits   = 1

[device.serial.rs485]
mode = "auto"
```

| Field | Type | Required | Default | Semantics |
|---|---|---|---|---|
| `unit_id` | 0…247 \| `"default_unspecified"` | ○ | unspecified → 1 | Modbus slave address; values >247 are rejected |
| `serial_port` | string | ✅ (exactly one of the two) | – | Explicit port name |
| `[device.serial.match]` | table | ✅ (exactly one of the two) | – | Pick the port by USB descriptors; resolved on every connect (survives COM renumbering) |
| `baud_rate` | integer | ○ | 9600 | Line speed; non-standard values only warn |
| `data_bits` | 5…8 | ○ | 8 | Frame bits |
| `stop_bits` | 1…2 | ○ | 1 | Stop bits |
| `parity` | `"none"`/`"odd"`/`"even"` | ○ | none | Parity |
| `word_order`, `byte_order` | `"be"`/`"le"` | ○ | – | Fallback orders (§1.3) |

`[device.serial.match]` (all fields optional, at least one required; every set
field must match the same port, non-USB ports never match; exactly one port
must hit, otherwise connect fails with the candidate list):

| Field | Type | Semantics |
|---|---|---|
| `usb_serial` | string | USB iSerialNumber, case-insensitive |
| `vid` / `pid` | integer (hex literal, e.g. `0x0403`) | USB vendor / product id |
| `product` | string | USB product string |
| `manufacturer` | string | USB manufacturer string |

`[device.serial.rs485]` (half-duplex line control; defaults in the table):

| Field | Type | Default | Semantics |
|---|---|---|---|
| `mode` | `"auto"`/`"kernel"`/`"rts"`/`"off"` | `auto` | `kernel` — Linux `TIOCSRS485`; `auto` — kernel when supported, otherwise nothing; `rts` — user-space RTS toggling on any OS; `off` — adapter handles direction |
| `rts_on_send` | bool | true | RTS level while transmitting |
| `rts_after_send` | bool | false | RTS level when idle |
| `delay_before_ms` | integer | 0 | Kernel mode: pause before transmission |
| `delay_after_ms` | integer | 0 | Kernel mode: pause before releasing the line |
| `rx_during_tx` | bool | false | Kernel mode: keep receiving while transmitting |
| `guard_ms` | number ≥ 0 | 1.0 | RTS mode: pause after the transmit queue drains |
| `echo` | `"off"`/`"strip"` | `off` | `strip` — drop the leading bytes that repeat our own frame (adapter/device echo) |

Two devices may not share a `serial_port` (trimmed, case-insensitive) — such a
configuration is rejected, except for devices of the same **RTU master line**:
they form one multi-drop bus and share one transport, with `unit_id` selected
per transaction (§2.6.4). On a bench the line is emulated: the core opens one
end of a virtual pair and `prism-sim` serves the other through a `[[serial]]`
block of the bench file
([`03_tooling/02_SIMULATOR.md`](../03_tooling/02_SIMULATOR.md)).

### 2.3 Serial ASCII — `transport = "ascii"`

Same `[device.serial]` table; the framing differs: every ADU is
`':' + hex(unit + PDU + LRC) + CRLF`, LRC is the two's-complement of the byte
sum. The client waits at most 1 s for a response, rejects foreign unit ids,
broken LRC and `function|0x80` exception frames.

```toml
[[device]]
name      = "energy_meter"
protocol  = "modbus"
transport = "ascii"

[device.serial]
serial_port = "COM12"
unit_id     = 3
baud_rate   = 9600

[[device.tag]]
name      = "active_power"
address   = 0
register  = "holding"
data_type = "word"
unit      = "kW"
scale     = 0.01
access    = "ro"
```

### 2.4 Modbus tag reference

`register` selects the function codes: `holding` — FC3 read / FC16 write;
`input` — FC4, read-only; `coil` — FC1 / FC5; `discrete` — FC2, read-only.
`data_type` defines the value size:

| `data_type` | Registers | Encoding |
|---|---|---|
| `bool` | 1 bit | coil/discrete, or a non-zero register |
| `word` / `int` | 1 | u16 / i16 |
| `dword` / `dint` | 2 | u32 / i32 |
| `real` | 2 | IEEE-754 f32 |
| `string` | `ceil(byte_len/2)` = 16 by default | bytes, `byte_order` inside each register |

Validation: `address` is required; `input`/`discrete`
must be `ro`; S7/OPC address fields are rejected.

### 2.5 Full `defaults.toml` example

```toml
# config/01_southbound/01_modbus/defaults.toml — applies to the devices of this
# directory only (see §1.4).
[defaults.device]
poll_interval_ms = 500
timeout_ms       = 2000

[defaults.reconnect]
count     = "infinite"
strategy  = "hold_infinite"
backoff   = "none"
base_delay_ms = 1000
max_delay_ms  = 30000

[defaults.tcp]
port = 502

[defaults.rtu]
baud_rate = 19200
parity    = "even"

[defaults.ascii]
baud_rate = 9600

[defaults.tag]
word_order = "be"
byte_order = "be"

[defaults.tag.fail]
fail_strategy = "last_known"
```

### 2.6 Modbus lines: master, slave/server and mirror

A **line** is a directory under `01_modbus/` that contains a TOML file with a
`[line]` section. Use a line when several devices share one physical bus, or
when Prism itself must act as a Modbus device for an external master.

The line owns the transport (port/baud or TCP endpoint). The devices on the
line own only their `unit_id` and tags.

#### 2.6.1 Roles at a glance

| `role` | Who initiates | What Prism does |
|---|---|---|
| `master` | Prism | Polls the devices (ordinary device pollers) |
| `slave` | the external master | Answers requests to **its own** `unit_id`; passively mirrors traffic to other unit ids |

`transport` selects the framing: `rtu`, `ascii` or `tcp`.

#### 2.6.2 Directory layout

```text
config/01_southbound/01_modbus/
├── io_controller/            # ordinary per-device config (TCP), no line.toml
│   └── plc.toml
└── rtu_meter/                # a LINE: any *.toml with a [line] section
    ├── line.toml             # [line]: role, transport, endpoint (recommended name)
    └── devices.toml          # [[device]] / [[device.tag]]
```

Rules:

- Any `*.toml` with a top-level `[line]` table is a line file; `line.toml` is
  the conventional name but the name is free (`00_bus.toml` works too).
  Exactly one line file per directory: two files with `[line]` are rejected as
  ambiguous. A directory without a line file is loaded as an ordinary device
  module, and its `[[device]]` blocks are treated as polled devices (typically
  failing with “serial section required”).
- `[[device]]` blocks may be written in `line.toml` itself; any other `*.toml`
  in the same directory is merged as devices. Do not repeat the same device in
  two files — that produces duplicate tags.
- A directory whose name starts with `#` is ignored by the config loader
  (the same convention as other disabled template folders).
- A line directory may be nested (for example
  `01_modbus/rtu_config/rtu_meter/`); the normal device loader does not descend
  into it.
- Everything under a line directory belongs to one generation: editing it is
  applied by a **generation swap plus a restart of the line listeners**; the
  pollers, scripts and other devices keep running.

A master line has no address of its own: it addresses slaves by their
`unit_id`. `[line].unit_id` is only meaningful for `role = "slave"` (Prism's
own address on the bus, 1..247).

#### 2.6.3 Slave line — Prism is the Modbus device

```toml
# config/01_southbound/01_modbus/rtu_meter/line.toml
[line]
name        = "rtu_meter"
role        = "slave"
transport   = "rtu"
enabled     = true
serial_port = "COM3"
baud_rate   = 57600
parity      = "none"
data_bits   = 8
stop_bits   = 1
unit_id     = 247           # Prism's own address on the bus, 1..247

# Optional half-duplex control, same fields as [device.serial.rs485]:
# [line.rs485]
# mode = "auto"
```

```toml
# config/01_southbound/01_modbus/rtu_meter/devices.toml
[[device]]
name         = "io_module"
unit_id      = 4            # the real slave on the bus
slave_offset = 0            # base in Prism's own register map

[[device.tag]]
name      = "module_di0"
address   = 0x50
register  = "holding"
data_type = "word"
access    = "rw"

[[device]]
name         = "plc_mirror"
unit_id      = 1
slave_offset = 1000

[[device.tag]]
name      = "oil_heat_signal"
address   = 120
register  = "coil"
data_type = "bool"
access    = "rw"
```

**Slave devices must not set `transport` or `[device.serial]`.** The line owns
the port. `unit_id` may also stay in a copied `[device.serial]` block; a
top-level `unit_id` wins. `slave_offset` is valid only for `role = "slave"`.

| Field | Semantics |
|---|---|
| `unit_id` | Address of the **real** slave on the bus (also used to attribute mirror frames) |
| `slave_offset` | Added to every tag address when the tag is served under **Prism's** `unit_id`; default 0 |

Address matching for the mirror always uses the real addresses (no offset).
Choose distinct offsets for devices whose addresses overlap in the same table:
Prism's own map is one flat register space, and the first matching tag wins.

##### What Prism answers (its own `unit_id`)

Prism serves FC1/2/3/4 reads and FC5/6/15/16 writes from the live tag registry.
`access`, `min`/`max` and alarm holds are respected. Unknown registers return
exception `0x02`; a mapped tag without a good sample returns `0x04`.

Broadcast (unit 0) writes are applied and never answered.

**Prism does not answer requests addressed to other unit ids.** A Modbus slave
has one address; a single server cannot answer for several units. To expose
several devices through Prism, place them in the same map under Prism's own
`unit_id` and separate overlapping addresses with `slave_offset`.

##### What Prism mirrors (other unit ids)

On RTU/ASCII Prism listens to every frame on the bus:

- **Reads (FC1–4).** Requests are paired with the slave's response; the covered
  tags are decoded with their `data_type`, `scale`, `offset`, word/byte order
  and published as normal samples.
- **Writes (FC5/6/15/16).** The written value is mirrored once the slave
  confirms the write: FC5/6 echo the request; FC15/16 answer with start and
  quantity. This is the usual case for output modules — a PLC writes them and
  never reads them back.
- Mirror values are **read-only**: a single-master bus has no slot for a second
  master, so Prism cannot write to foreign slaves.
- A device becomes `online` after the first matched mirrored value; before that
  it is `offline` and its tags have no data.
- The tag's `register` table must match the wire function code:
  `holding` for FC6/FC16, `coil` for FC5/FC15. A mismatch is reported in the
  log as `no tag matched`.

A TCP slave line has no shared bus and therefore no passive mirror: clients see
only Prism's own map. A request for another unit id is answered with the
gateway exception `0x0B`.

#### 2.6.4 Master line — Prism polls the bus

```toml
# config/01_southbound/01_modbus/plc_line/line.toml
[line]
name        = "plc_line"
role        = "master"
transport   = "rtu"
serial_port = "COM7"
baud_rate   = 19200

[[device]]
name    = "plc1"
unit_id = 5

[[device.tag]]
name      = "speed"
address   = 0
register  = "holding"
data_type = "word"

[[device]]
name    = "plc2"
unit_id = 6

[[device.tag]]
name      = "speed"
address   = 0
register  = "holding"
data_type = "word"
```

`role = "master"` builds ordinary polled devices: the line supplies the
transport, each `[[device]]` supplies `unit_id` and tags.

- An **RTU** master line owns one physical bus and may list several devices.
  They share one port; Prism serializes transactions and selects the device's
  `unit_id` before each request. A per-transaction timeout keeps an absent
  slave from blocking the rest of the line. All devices of the line must use
  the same frame format (the line's `baud_rate`, `data_bits`, `stop_bits`,
  `parity`, `rs485`). Duplicate `unit_id` values are rejected.
- An **ASCII** master line still supports one device per port.
- A **TCP** master line may list several devices; each gets its own connection.
  `connections = N` (1…16, default 1) in `[line]` opens N sessions per device and overlaps the independent register-table reads in one scan. A device that accepts only one client must stay at 1; the default keeps the original one-request-at-a-time behaviour.
- A master line must not use `slave_offset`.
- Devices from different lines, or direct `[device.serial]` devices, still
  cannot share a port.

#### 2.6.5 Bridging values that are not on the bus

A slave-line tag is a separate tag in Prism's store. If the value is produced
by another device (for example, a PLC coil polled over TCP), the line will not
see it on RS-485 — there is no such traffic. Copy it explicitly with
`mirror_to` on the **source** tag:

```toml
# plc/heaters.toml — the polled PLC coil
[[device.tag]]
name      = "oil_heat_signal"
address   = 120
data_type = "bool"
register  = "coil"
access    = "rw"
mirror_to = "plc_mirror.oil_heat_signal"
```

After every Good poll of the source the value is written to the line tag
host-side (slave tags have no poller, so the write applies immediately). The
line's register map then serves it to an external master. This is a bridge
inside Prism, not a capture of RS-485 traffic.

#### 2.6.6 Diagnostics

The slave listener logs its lifecycle and the first frame of every observed
unit/function-code pair:

```text
[Slave] Modbus RTU line 'rtu_meter' listening on COM3 (unit 247, 2 device(s), 6 tag(s))
[Slave] observed unit 4 fc 6 start 80 qty 1 (first frame for this unit/fc)
[Slave] Device 'io_module' is ONLINE (mirror follows unit 4)
```

Useful lines and what they mean:

| Log line | Meaning |
|---|---|
| `cannot open COM3: ... (os error 5)` | The port is held by another process (second Prism, `prism-dbg`, PLC tool, sniffer). The task retries every 2 s and starts by itself once the port is free. |
| `serial listener failed: ...` | The port opened but the stream failed; the task restarts after 2 s. |
| `observed unit U fc F start A qty Q` | A CRC-valid request from the bus reached the mirror decoder. `F` is the wire function code. |
| `no tag matched (check the tag register/address ...)` | The frame arrived, but no line tag has this table/address. Check `register` (FC6/16 → holding, FC5/15 → coil) and `address`. |
| `Device '...' is ONLINE` | The first mirrored value matched a tag; the device is green in the debugger. |

Step-by-step when a line shows no values:

1. **Is the listener running?** Look for the `listening on ...` line. If it is
   followed by `cannot open`, free the port: close `prism-sniff`, another
   Prism instance, the PLC programming tool and `prism-dbg`'s direct Modbus
   source. Windows COM ports are exclusive.
2. **Is the bus alive?** Use a passive tap: `prism-sniff` with a `[[source]]`
   `kind = "serial"`, `mode = "tap"`, the same port/baud. It never writes. If
   the port is held by Prism, use a **second** USB-RS485 adapter as the tap.
   The sniffer prints the real `unit/fc/address/value` of every frame.
3. **Does the tag match the frame?** Compare the sniffer's `unit`, `fc` and
   `address` with the line device's `unit_id`, `register` and `address`.
4. **Right physical segment?** The adapter must tap the same A/B pair (and
   ground) as the PLC↔module bus — not another port of the PLC and not an
   expansion bus. Try swapping A/B; check the baud/parity/stop bits.
5. **Simulator?** `prism-sim` does not emulate a slave line: it serves only
   devices with a transport (`tcp`/`rtu`/`ascii`). Line tags never appear as a
   live Modbus endpoint in the simulator; use the real bus or a manual master.

The RTU listener delimits frames by known Modbus lengths plus CRC, not only by
the 3.5-character idle gap. A request and its immediate echo (often less than
2 ms apart at 57600 baud) are therefore split correctly instead of being
dropped as one invalid frame.

#### 2.6.7 Port ownership and reload

A serial port can be owned by exactly one party: a master device and a slave
line on the same port are rejected at load time. Comment out the RTU device
while Prism listens as a slave.

Edits anywhere under a line directory are applied without stopping the rest
of the program: Prism rebuilds the tag/alarm generation (state is carried
over), then stops and reopens only the line listeners, because a listener owns
its port or socket and bakes the register map at start. Pollers, scripts,
compute/ML/report runners and MQTT stay connected; a reload of one line does
not restart the other lines' data flow. Deleting `line.toml` stops that line's
listener as well. Other device modules keep their granular reload behavior
(§1.4).

The old `01_modbus/00_slave/` layout is no longer special: a `00_slave`
directory with config files but no `line.toml` is rejected with a migration
hint. Create `line.toml` there (or move its files to a line directory) and set
`role = "slave"`, `transport = "rtu"`.

#### 2.6.8 Worked example — oil stand

The pilot has a PLC as the RTU master writing a remote I/O module:

```text
PLC ── Modbus RTU (57600 8N1) ──► remote I/O (unit 4, holding 0x50)
 │
 └── RS-485 A/B also tapped by the PC adapter (COM3)

Prism (unit 247) hears: 04 06 00 50 00 01 48 4E  (write 1 to 0x50)
                        04 06 00 50 00 01 48 4E  (echo)
```

Configuration:

- `rtu_meter/line.toml`: `role = "slave"`, COM3, 57600, own `unit_id = 247`.
- `rtu_meter/devices.toml`: `io_module` with `unit_id = 4`,
  `module_di0` at holding `0x50`.
- The PLC also owns a TCP coil `plc.oil_heat_signal`; a `mirror_to`
  on that tag copies it into `plc_mirror.oil_heat_signal` (offset 1000)
  so an external RTU master can read it from Prism's map.

Expected result: `module_di0` follows the PLC's PWM writes, the device goes
online, and an external master polling Prism at unit 247 reads:
- holding `0x50` → `module_di0`;
- coil `1000 + 120` → the bridged heat signal.

---

## 3. S7comm (`config/01_southbound/02_s7comm/`)

```toml
# config/01_southbound/02_s7comm/plc_s7/plc.toml
[[device]]
name     = "plc_s7"
protocol = "s7comm"

[device.s7]
host = "192.168.1.10"    # the stand bench uses 127.0.0.1
port = 102
rack = 0
slot = 1
request_gap_ms = 10

[[device.tag]]
name      = "motor_speed"
data_type = "word"
unit      = "rpm"
access    = "ro"

[device.tag.s7]
area   = "db"
db     = 1
offset = 0
```

### 3.1 `[device.s7]`

| Field | Type | Required | Default | Semantics |
|---|---|---|---|---|
| `host` | string | ✅ | – | PLC address (ISO-on-TCP) |
| `port` | u16 | ○ | 102 | TCP port; `0` invalid |
| `rack` | 0…7 | ○ | 0 | Rack number → remote TSAP |
| `slot` | 0…31 | ○ | 1 | Slot number → remote TSAP |
| `request_gap_ms` | integer ≤ 1000 | ○ | 0 | Minimum pause between two S7 jobs; classic S7-300 CPUs have a single PG resource and reject an overrun job queue |

A device with `protocol = "s7comm"` must **not** set `transport`,
`[device.tcp]`, `[device.serial]` or `[device.opcua]`.

### 3.2 S7 tag addressing — `[device.tag.s7]`

| Field | Type | Required | Default | Semantics |
|---|---|---|---|---|
| `area` | `"db"` \| `"mk"` \| `"pe"` \| `"pa"` | ○ | `db` | Data block / flag (merker) / inputs / outputs |
| `db` | u16 | only for `area = "db"`, > 0 | 0 | DB number; for `mk`/`pe`/`pa` it must be `0` |
| `offset` | u16 | ✅ | – | Byte offset inside the area |
| `bit` | 0…7 | only for `bool` | – | Bit inside the byte; `bool` requires it, other types must omit it |

Rules and notes:

- numbers are **big-endian** (S7 native): `word`/`int` 2 bytes,
  `dword`/`dint`/`real` 4 bytes;
- `pe` (inputs) is read-only; `pa`, `db`, `mk` are writable;
- strings: `data_type = "string"` plus `string_format = "s7"` (default) reads a
  S7 `STRING[N]` with its 2-byte header (`byte_len` is the payload length,
  32 by default); `string_format = "raw"` (`chars`/`bytes`) reads a CHAR array
  without header;
- neighbouring tags are merged into larger S7 jobs (gap ≤ 4 bytes); a block the
  CPU rejects is re-read tag-by-tag so one bad address does not mute the rest;
- `address`, `register` and `node_id` are rejected on S7 tags.

### 3.3 S7comm server lines: Prism as an S7 device

A directory under `02_s7comm/` with a TOML file containing a `[line]` section
is a **line**, not a client device. `line.toml` is the conventional name, but
any `*.toml` works; two line files in one directory are rejected. The line
answers ISO-on-TCP (RFC 1006) clients as an S7 CPU: COTP connection confirm,
setup communication, Read Var and Write Var. The memory map is built from the
usual `[[device.tag]]` blocks with `[device.tag.s7]` addresses.

```toml
# config/01_southbound/02_s7comm/prism_cpu/line.toml
[line]
name     = "prism_cpu"
role     = "server"      # server | slave (alias); master is rejected
listen   = "0.0.0.0:102"
pdu_size = 480           # negotiated maximum, 240..=960

[[device]]
name = "prism_cpu"

[[device.tag]]
name      = "temperature"
data_type = "real"
access    = "rw"
[device.tag.s7]
area   = "db"
db     = 1
offset = 4
```

- **`role = "server"`** (alias `"slave"`) — Prism never initiates a
  connection. `listen` defaults to `0.0.0.0:102`; `pdu_size` defaults to 480.
  `role = "master"` is rejected: keep a normal S7 client folder with
  `[device.s7]` instead.
- **Addressing** is the same as §3.2: `db`/`mk`/`pa`/`pe`, big-endian,
  `bool` + `bit` for bit tags, S7 `STRING[N]` or raw CHAR arrays. Overlapping
  byte/bit ranges inside one line are rejected.
- **Reads** return live registry values. A read range may include gaps between
  mapped tags; gaps are zero-filled. A range with no mapped tag returns item
  error `0x0A`, a bad-quality tag `0x01`.
- **Writes** must fully cover every tag they touch: an unmapped gap, a partial
  multi-byte value, a read-only tag or a write to `pe` is rejected
  (`0x05`/`0x03`). Accepted writes use the same command path as a Modbus slave
  line: scale/limits, alarm-hold checks, MQTT telemetry and the debugger see
  them immediately.
- **Multiple items** per Read Var / Write Var are supported, with one return
  code per written item.
- **Not implemented**: SZL/clock/block upload/download and other USER_DATA
  services answer with an S7 error; symbolic/optimized S7 access is
  not available — use absolute DB/area addresses. A server line has no bus
  mirror: every client sees Prism's own map.
- **Listen conflicts** with another S7 server line or a Modbus TCP slave line
  are rejected at load time. Any edit inside a line directory triggers a full
  reload, so the socket is released and the map is rebuilt.
- A copied client device folder can be reused as a starting point; its
  `[device.s7]` host/port is ignored because the line owns the endpoint.

---

## 4. Virtual Tags (`config/01_southbound/04_virtual_tags/`)

Virtual devices have no transport and never run a poller; an evaluator ticks
them with `eval_interval_ms`. A tag runs in one of three modes:

| Mode | Fields | Behaviour |
|---|---|---|
| expression | `expression` | Rhai expression (or statement block) evaluated every tick against the registry (`read("io_controller.flow")`) |
| script_func | `script_func` | Name of a Rhai function; the first enabled script that defines it is called |
| scratch-pad | none of the above (+ `initial_value`, `access = "rw"`) | Written from the outside (MQTT/OPC/Rhai); the evaluator re-publishes the stored value |

If both `expression` and `script_func` are set, the expression wins and the
function is the fallback for a non-finite/None result. Evaluation errors keep
the previous value and drop quality to Bad (the alarm tracker is reset). A
non-finite result reads as `NaN` (Bool coerces to 0). String tags are stored in
the alarm store and published as text; alarm rules apply to numeric values.

```toml
# config/01_southbound/04_virtual_tags/calculations.toml
[[device]]
name     = "calculations"
protocol = "virtual"

[[device.tag]]                 # expression
name       = "pressure_drop"
data_type  = "float"
unit       = "Pa"
expression = 'read("io_controller.pressure_in") - read("io_controller.pressure_out")'

[[device.tag]]                 # scratch-pad
name          = "system_ready"
data_type     = "bool"
access        = "rw"
initial_value = 0.0
```

`defaults.toml` of the directory fills `eval_interval_ms` (default 500) and,
for tags without their own `data_type`/`unit`, the `data_type` (default
`float`) and `unit`.

**Legacy flat format** (`scripts/bindings.toml` or `config/01_southbound/04_virtual_tags.toml`)
is still read: `[defaults]` + `[[virtual_tag]]` with `device` (namespace,
default `virtual`), `name`, `description`, `unit`, `expression`, `script_func`,
`initial_value`, `data_type` (`float`/`bool`/`int`/`string`). Legacy entries
have no `access` control (always writable) and ignore `[defaults].data_type`;
`depends_on` is accepted for compatibility and not used.

Virtual tags are still tags: they count toward the license quota
([`06_operations/01_LICENSING.md`](../06_operations/01_LICENSING.md)), can
carry alarm rules ([`04_logic/02_ALARMS.md`](../04_logic/02_ALARMS.md)) and are
exported to OPC UA/MQTT like physical ones.

---

## 5. Tag History (`config/01_southbound/06_history/history.toml`)

History is an optional in-memory ring buffer per tag. It is not written to
disk; Rhai scripts (`history(tag, window_ms)`) and ML feature assembly read it.
Only accepted samples with good quality are stored.

```toml
[defaults]
enabled   = true
depth     = 600       # samples per tag (1..=100000)
sample_ms = 500       # at most one sample every 500 ms (0 = every update)

[[tag]]
id = "plc1.temperature"

[[tag]]
id = "calculations.temperature_f"
```

| Key | Default | Meaning |
|---|---|---|
| `enabled` | `true` | Turn history collection on or off. |
| `depth` | `600` | Ring-buffer size per tag. Memory is roughly `depth * 32` bytes per tag. |
| `sample_ms` | `500` | Minimum interval between stored samples; `0` stores every accepted update. |

A missing file means history is disabled. The file may also live in the legacy
`config/history.toml` location.
