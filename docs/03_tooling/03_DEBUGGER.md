# `prism-dbg` — debugger and live panel

`prism-dbg` is the operator/debugger side of the bench. It reads the instance
`config/**`, connects to the Prism debug API (`[debug]`) or to a simulator
Control API, and shows live tags, alarms, device counters, the log ring and the
alarm journal. The same binary provides the headless `control`, `watch`, `tags`
and `modbus` commands for scripts and repeatable checks.

> **Terminal required for the panel.** Running `prism-dbg` without a command, or
> with `tui`, opens the interactive panel only when stdin **and** stdout are
> terminals. Without a terminal it exits with code `2` and a message pointing at
> the headless commands; there is no "serve instead" fallback. Double-clicking
> the binary in a desktop session works because it has a terminal.
>
> Run the panel maximized. The tag table adds or drops its optional columns with
> the available width. The selected-tag detail, the status line and the bottom
> key hints wrap instead of being clipped; the table gives up the extra rows, so
> important diagnostics such as the force author, the alarm owner or the reload
> banner stay visible.

## CLI synopsis

```sh
prism-dbg                                     # panel (TTY required; same as `tui`)
prism-dbg tui [--period <sec>] [--sniff <sniff.toml>]
prism-dbg --sniff <sniff.toml> control list
prism-dbg control list
prism-dbg control get <tag>
prism-dbg control set <tag> <value>
prism-dbg control force <tag> <value>
prism-dbg control freeze <tag>
prism-dbg control release <tag>
prism-dbg control release_all
prism-dbg control stats
prism-dbg control pause
prism-dbg control resume
prism-dbg control shutdown
prism-dbg control reload_status
prism-dbg control reload_confirm
prism-dbg control reload_reject
prism-dbg watch <tag> [<tag> ...] [--period <sec>] [--duration <sec>]
prism-dbg tags [--report <file>]
prism-dbg --device <name|toml|dir> modbus read <1|2|3|4> <address> <count>
prism-dbg --device <name|toml|dir> modbus write <5|6> <address> <value>
prism-dbg --modbus <host:port> [--unit <1..=247>] modbus write <15|16> <address> <value> [...]
prism-dbg --help
prism-dbg --version
```

Flags may appear before or after the command.

| Flag | Meaning |
|---|---|
| `--config <file>` | Debugger defaults from `dbg.toml` (see below). Default lookup: next to the binary, `<instance>/dbg.toml`, `<instance>/devtools/debugger/dbg.toml`, then the current directory. Explicit flags win. |
| `--sim <file>` | Bench file. Default: `<instance>/devtools/simulator/sim.toml` when that file exists. |
| `--sniff <file>` | Sniffer config. Adds the read-only `prism-sniff` bench API from its `[control]` section. An explicit `--sniff` is preferred over the SUT and the simulator; without it, `<instance>/devtools/sniffer/sniff.toml` is used as a fallback. |
| `--sniff-control <host:port>` | Direct `prism-sniff` Control API without a config file. The candidate is labelled `SNIFF`, so read-only guards, `e`/`E` and Discover work; frame-rule commits need `--sniff` for the file path. An explicit `--sniff` file wins when both are given. |
| `--poll-modbus` | Legacy: actively poll Modbus TCP devices when no Control API is connected. Off by default: polling is Prism's job, and the passive sniffer supplies observed values instead. |
| `--control <host:port>` | Use only this Control API endpoint; overrides `--sim` and the instance `[debug]` discovery. With `--control`, only `--token` supplies a token. |
| `--token <token>` | Token sent in every request; overrides the token from the bench `[control]` section or the core `[debug]` section. |
| `--metrics <host:port>` | Companion Control API polled only for `stats.diagnostics` (CPU/RAM, counters, devices) while the tag endpoint is the read-only sniffer. Tags, writes and Discover still come from the sniffer. |
| `--metrics-token <token>` | Token for `--metrics` (the core `[debug]` token). |
| `--modbus <host:port>` | Modbus TCP endpoint directly; overrides `--device`. Unit defaults to `1` unless `--unit` is given. |
| `--device <name or path>` | Device from the instance Modbus configuration, or an explicit device config file/folder. Transport, `host:port` and unit id come from its `[[device]]` blocks. |
| `--unit <1..=247>` | Modbus unit id override. Without it, the device's unit id, the bench `[modbus].unit_id`, or `1` for `--modbus` is used. |
| `--report <file>` | Machine-readable output. Format depends on the command (see below). |
| `--period <sec>` | Poll period for `watch` and the panel. Default `0.5`. The panel raises values below `0.05` to 50 ms. |
| `--duration <sec>` | `watch` only: stop after this wall-clock time. |
| `--help`, `--version` | Print help/version and exit `0`. |

## Connection and endpoint discovery

Candidates are built in this order and deduplicated by address:

1. `--control <host:port>`, when given (the only candidate in that case);
2. an explicit `--sniff <sniff.toml>`;
3. an explicit `--sniff-control <host:port>` (skipped when `--sniff` is given);
4. the core's native debug API, when `config/00_core/00_app.toml` has
   `[debug] enabled = true` (listen defaults to `127.0.0.1:7200`);
5. the standard `<instance>/devtools/sniffer/sniff.toml` `[control]` section;
6. the bench file `[control]` section (listen defaults to `127.0.0.1:7100` when
   the section is present without a `listen` key).

A `[source]` block in `dbg.toml` fills the same fields as the corresponding
flags (a primary CLI endpoint still wins), so the list above applies unchanged.

The core comes first among automatic sources because it also reports the
process metrics shown on the top line. The sniffer follows it: when Prism is
not running, the debugger falls back to the observed bus values. The simulator
is the last fallback. With an explicit `--sniff`, the sniffer is the preferred
candidate.

The sniffer's own `stats` has no `diagnostics` block, so CPU/RAM and the core
counters disappear when the panel follows the sniffer. `--metrics <host:port>`
(plus `--metrics-token`) adds a companion connection to the core's debug API:
while the tag endpoint is the sniffer, the panel polls only `stats` there and
merges its `diagnostics` into the header and the Diagnostics screen. Tags,
writes and Discover still come from the sniffer. If the metrics endpoint is
down, the panel keeps working without the process metrics.

A `SNIFF` connection is **read-only towards the bus**: `list`, `get`, `stats`,
`logs` and `rules` work; `set`, `force`, `freeze`, `release`, `pause` and Prism
reload commands answer `unsupported`, and the panel labels such attempts
instead of sending them. The one sniffer-specific mutation is `reload_rules`,
used only after the panel commits a frame-field byte order or layout into
`sniff.toml`.

When `sniff.toml` contains `kind = "prism"`, the sniffer subscribes to Prism's
`[mirror]` and exposes the same decoded tags through its bench API. In that
case values are live even while Prism runs, but they are still observations:
the debugger keeps the `SNIFF` label and the read-only guards. An explicit
`--sniff` intentionally prefers the sniffer over the core; without it, the
core `[debug]` endpoint is preferred and the mirror-fed sniffer remains a
fallback for when Prism is stopped.

Sniffer tags may come from Modbus readings or from `[[frame_rule]]` maps for
unknown frames. A frame-rule tag carries the last raw frame and its field
metadata, so `b`/`Shift+B` previews alternative byte orders on those real
bytes. `Enter` writes `order = "..."` into the matching
`[[frame_rule.field]]` in `sniff.toml` and asks the sniffer to `reload_rules`;
the next matching frame is decoded with the new order, without restarting
either process. Normal configured tags still commit into `config/**` exactly as
before. The order labels are shared by both paths (`ab`, `ba`, `abcd`, `cdab`,
`badc`, `dcba`). Press `e` to select the field's byte range visually: `←`/`→`
move the cursor, `Space` re-anchors the selection, and `Enter` writes `at`
(preserving the field type when the selected width matches, otherwise inferring
`u8`/`u16`/`u32`) into `sniff.toml` and reloads the rules. `E` opens the exact
`at type mask shift` prompt prefilled with the selected range, writes
`at`/`type`/`mask`/`shift`, keeps `order` valid for the new width and reloads
the rules; `Esc` cancels either mode. A frame-rule commit needs the
`sniff.toml` path: pass `--sniff <file>` or use the standard
`<instance>/devtools/sniffer/sniff.toml` layout.

Behavior differs between headless commands and the panel:

- Headless `control` and `watch` probe the candidates and use the first one that
  accepts a connection. If none is reachable they abort with an error naming
  `--control`/`--sim`.
- Endpoint polling connects in the background: the panel starts immediately,
  retries the current candidate about once a second, rotates through the
  candidates on connection failures, and retries the preferred endpoint in the
  background about every 5 seconds while running on a fallback. Both configured
  services stay visible in the title even when only one is connected.
- Panel `stats`/`list`/`logs` polls use a 1 s socket timeout. A stale or
  half-open session is dropped and its candidate retried after the normal
  reconnect delay; the 8 s timeout remains for writes and reloads, so a stopped
  core cannot freeze the UI.
- `tags` needs no endpoint at all.

### Title and link state

The title has this shape:

```text
prism-dbg · LINK <services> · <state> · prism CPU … · RAM … · handles … · poll cycle … · read … · lag p99 … · <endpoints> · t=… · tick … · N live · N forced
```

`LINK` is `PRISM`, `SNIFF`, `SIM`, `PRISM+SNIFF`, `PRISM+SIM`, `SNIFF+SIM`,
`PRISM+SNIFF+SIM`, `API` (explicit `--control` endpoint) or `none`. Online
presence files add discovered bench services to the badge even when they are
not configured candidates. `<state>` is `RUNNING`, `PAUSED`, `offline`, or `no
control api`. With candidates configured, the endpoint part lists every one
with its label and address, for example `PRISM 127.0.0.1:7200 · SNIFF
127.0.0.1:7300 · SIM 127.0.0.1:7100`. There is no `(1/2)` position counter.

On a Prism connection the top line carries CPU/RAM/handle metrics; a simulator
endpoint does not publish them, so the metrics show `-`. The `poll` segments
show the device with the worst lag p99: the full cycle interval, the last read
duration and the 99th percentile of `cycle − poll_interval_ms` over the last
256 completed cycles. They stay `-` until the core has measured two successful
cycles on some device. Linux now samples real
CPU (`/proc/self/stat`), RSS (`/proc/self/statm`) and open descriptors
(`/proc/self/fd`), so an Orange Pi class board reports measured values rather
than `0.0%`. CPU is a share of the whole machine (all cores), EMA-smoothed; 0.1%
resolution is one per-mille unit. Windows uses the process counters; other
platforms still report CPU/handles as unknown (`0`).

### Catalog and offline panel modes

- **Catalog mode** (no candidates at all: no `--control`, `[debug]` disabled or
  absent, no sniffer `[control]` and no bench `[control]`): the panel still
  opens. It shows every tag and alarm rule of `config/**` with its passport.
  The status line says `catalog: no control api — showing config/** only (use
  --control/--sim for live values)`. Values require a Control API; the passive
  `prism-sniff` mirror is the intended source without Prism. The legacy
  `--poll-modbus` flag still enables active Modbus TCP polling and `s` writes
  over Modbus, but it is off by default because polling is Prism's job.
- **Offline mode** (candidates configured but unreachable): the panel keeps the
  last snapshot when one exists, retries, and does not switch to catalog mode.
  With `--poll-modbus`, configured Modbus registers are additionally polled
  directly.
- **No instance discovered**: the status line says
  `no config/** discovered — run from the instance root or pass --sim`; the
  endpoint logic is unchanged.

Headless `control` and `watch` do not have a catalog mode: without a reachable
candidate they fail.

## Configuration file

`prism-dbg` reads an optional `dbg.toml` with defaults for the panel and the
headless commands. The file is not required: without it the endpoint discovery
above applies. The thermal-stand instance ships `devtools/debugger/dbg.toml`
next to `prism-dbg.exe`.

### Lookup

1. `--config <file>` — a missing or invalid file is a startup error;
2. `dbg.toml` next to the binary (`<instance>/devtools/debugger/dbg.toml`);
3. `<instance>/dbg.toml`;
4. `<instance>/devtools/debugger/dbg.toml` (useful when the binary itself is
   a build artifact outside the instance);
5. `dbg.toml` in the current directory.

The instance root is derived like `--sim`: from the bench path, the current
directory or the executable location.

### Precedence

Explicit CLI flags win over `[panel]`, `[source]` and `[metrics]`:
`--control`, `--sniff`, `--sniff-control`, `--sim`, `--token`, `--metrics`,
`--metrics-token`, `--modbus`, `--device`, `--unit`, `--period`.
`--poll-modbus` only turns polling on; omit `panel.poll_modbus` to keep it off.

A primary endpoint flag (`--control`, `--sniff`, `--sniff-control`, `--sim`)
suppresses `[source]` for the tag endpoint. The remaining defaults still apply:
`[panel].period`, `[metrics]`, `[modbus]` and `source.token` (unless `--token`
is given).

### Schema

#### `[panel]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `period` | float, seconds | `0.5` | Poll period for the panel, `watch` and `discover`. Must be finite and > 0. The panel raises values below `0.05` to 50 ms. |
| `poll_modbus` | bool | `false` | Legacy active Modbus polling (same as `--poll-modbus`). Polling is Prism's job; enable only when there is no Control API. |

#### `[source]`

| Key | Type | Meaning |
|---|---|---|
| `kind` | `sniff` \| `control` \| `sim` \| `catalog` | Which endpoint supplies tags. When omitted it is inferred from the endpoint that is set. |
| `control` | `host:port` | `kind = "control"`: Prism/core Control API. `kind = "sniff"`: the sniffer's Control API **directly**, without a `sniff.toml`. |
| `sniff` | path | `sniff.toml` for `kind = "sniff"`. When omitted, the default `devtools/sniffer/sniff.toml` is used unless `control` is set. |
| `sim` | path | Simulator bench file for `kind = "sim"`. Default `devtools/simulator/sim.toml`. |
| `token` | string | Token for the chosen tag endpoint. `--token` overrides it. |

`kind` inference: a set `control` means `control`, otherwise a set `sniff`
means `sniff`, otherwise a set `sim` means `sim`, otherwise `catalog`. For a
**direct sniffer Control API** set `kind = "sniff"` explicitly — a bare
`control` is interpreted as a Prism/core endpoint.

If both `sniff` and `control` are set for `kind = "sniff"`, the file wins: it
carries the endpoint and the frame rules used by `e`/`E` commits. A bare
`control` still supports tags, `b`/`B`, `e`/`E` previews and Discover, but not
writing `[[frame_rule]]` changes back to a file.

#### `[metrics]`

| Key | Type | Meaning |
|---|---|---|
| `control` | `host:port` | Companion Control API polled only for `stats.diagnostics`: CPU/RAM, uptime, counters, devices, alarms. Used only while the tag endpoint is a sniffer; ignored for `control`/`sim` sources. |
| `token` | string | Token for the companion endpoint (the core `[debug]` token). `--metrics-token` overrides it. |

#### `[modbus]`

| Key | Type | Meaning |
|---|---|---|
| `endpoint` | `host:port` | Default for the `modbus` command (same as `--modbus`). |
| `device` | name, file or folder | Default for the `modbus` command (same as `--device`). |
| `unit` | `1..=247` | Modbus unit id override (same as `--unit`). |

The `[modbus]` block supplies defaults for the headless `modbus` command. The
panel's legacy `--poll-modbus`/`panel.poll_modbus` polls the device list from
the bench file (`devtools/simulator/sim.toml` `[modbus]`), not this block.

### Source kinds

| `kind` | Tags from | `e`/`E` and frames | Discover | Writes (`s`/`f`/`x`) |
|---|---|---|---|---|
| `sniff` + `sniff` file | the file's `[control]` section | yes, commits go to the file | yes | read-only; `e`/`E` commit rules only |
| `sniff` + `control` | the direct Control API | `e`/`E` previews work; commits need a file | yes | read-only |
| `control` | the core/API debug endpoint | no synthetic register tags | no | yes, through the core |
| `sim` | the bench file `[control]` | no synthetic register tags | no | yes, through the simulator |
| `catalog` | no endpoint | no | no | no (offline catalog) |

### Examples

Sniffer tags with CPU/RAM from the Prism controller (the thermal bench):

```toml
[panel]
period = 0.5

[source]
kind = "sniff"
sniff = "devtools/sniffer/sniff.toml"

[metrics]
control = "192.168.0.101:7200"
token = "9cbd..."
```

Direct mode: tags and CPU/RAM from the core, no sniffer:

```toml
[source]
kind = "control"
control = "192.168.0.101:7200"
token = "9cbd..."
```

A remote sniffer without a local `sniff.toml` (read-only previews, no rule
commits):

```toml
[source]
kind = "sniff"
control = "192.168.0.16:7300"
```

Simulator or catalog:

```toml
[source]
kind = "sim"
sim = "devtools/simulator/sim.toml"
# kind = "catalog"
```

CLI overrides still work with a config: `prism-dbg --config dbg.toml --control
127.0.0.1:7200 --token t control list` uses the CLI endpoint and token, while
`[metrics]`/`[modbus]`/`period` continue to come from the file.

### Paths and validation

- Relative paths are tried as written, then against the `dbg.toml` directory,
  then against the instance root.
- Unknown keys are rejected (a typo is a startup error, exit `2`).
- `panel.period` must be finite and > 0; `modbus.unit` must be `1..=247`;
  `kind = "control"` requires `source.control`.
- `--config` errors when the file is missing; the default lookup silently
  skips absent files.

### Headless commands

`control`, `watch` and `discover` use the same resolved options, so a config
that works for the panel also works for scripts. `tags` loads the file but needs
no endpoint; `modbus` uses `[modbus]` and the same `unit`/`device` precedence.

## Headless commands

### `control`

| Command | Behavior |
|---|---|
| `control list` | Prints `tag`, `role`, value, plus `[no data]` for a bad sample and `[forced=…, computed …]` when an override is active. It does **not** print register metadata; use `tags` or the panel's selected-tag line for the config passport. |
| `control get <tag>` | One line `tag = value` with the same flags. |
| `control set <tag> <value>` | Real write through the endpoint's write path: the data type and `min`/`max` limits apply, exactly as for an MQTT/OPC command. Prints `tag = value (external)` or the rejection reason. Use `force` to inject an out-of-range value for testing. |
| `control force <tag> <value>` | Debug override: every reader sees the value while the override is active. Finite/type checks still apply, but `min`/`max` and raw clamping do not — this is the way to test `-10` on a 0..100 % tag. |
| `control freeze <tag>` | Override at the tag's current effective value. |
| `control release <tag>` | Remove one override; prints whether it was forced. |
| `control release_all` | Remove the overrides owned by this connection and print the count. |
| `control stats` | Simulator: instance name (`[sim].name`), simulated time/tick, objects, tags, speed, paused. Prism: instance name and also uptime, MQTT published/dropped, accepted/rejected commands, read/write counters, RAM/CPU/handles and per-device counters. The `--report` JSON also carries the per-device poll timing (`cycle_ms`, `read_ms`, `lag_ms`, `lag_p99_ms`). |
| `control pause`, `resume`, `shutdown` | Served by the simulator. The Prism debug API answers `unsupported`; the command exits `1`. |
| `control reload_status`, `reload_confirm`, `reload_reject` | Read, apply or discard the staged configuration change. Served by both endpoints. |

`control` with no operation, or with an unknown operation, is a usage error.

Capability matrix for the two endpoints:

| Operation | Prism core `[debug]` | Simulator `[control]` |
|---|---|---|
| `list`, `get`, `set`, `force`, `freeze`, `release`, `release_all`, `stats` | yes | yes |
| `pause`, `resume`, `shutdown` | `unsupported` | yes |
| `reload_status`, `reload_confirm`, `reload_reject` | yes | yes |
| `reload_full` (API operation) | yes | no |
| `logs` (used by the panel) | yes | no |

`reload_full` is an API operation on the core; `prism-dbg` has no
`control reload_full` subcommand. The panel's `r` key uses a different path (see
[Reload screen](#reload-screen)).

Error responses carry a code: both APIs use `bad_request`, `unauthorized`,
`unknown_tag`, `read_only`, `wrong_type`, `internal` and `busy`; the core also
uses `unsupported`, `protected`, `no_value` and `alarm_hold`. Any error response
makes the command exit `1`.

### `watch`

```sh
prism-dbg watch io_controller.flow_sp io_controller.temperature_pv --period 0.2
prism-dbg watch io_controller.flow_sp --duration 30 --report samples.jsonl
```

`watch` polls `list` once per period and prints one line per tag:

```text
[t=12.500] plc1.temperature = 153.2 (+0.5) [forced=150, computed 153.2]
```

A bad sample prints `[no data]`; a string tag prints its text. With
`--duration` the command stops after that wall-clock time; without it, it runs
until interrupted. Unknown tags abort the command. `--report` writes JSON Lines,
one object per sample per tag, with `t`, `tick`, `tag`, `role`, `value`, `raw`,
`quality`, `computed` and `forced`.

### `discover`

Passive field discovery over the sniffer's synthetic register tags:

```sh
prism-dbg --sniff sniff.toml discover --period 0.5 --duration 10
prism-dbg --sniff sniff.toml discover --duration 10 --report discover.json
```

The command samples the Control API once per period. Registers published as
`sniff_<source>.<unit>.<area>.<address>` are grouped into consecutive runs, and
`infer-core` scores 16-bit (`word`/`int`) and 32-bit (`dword`/`dint`/`real`)
interpretations, including every byte permutation. Strings of at least 8
printable bytes are detected as `string`. The table has one row per inferred
field:

```text
SOURCE                 UNIT AREA      ADDR SP TYPE   ORDER CONF          VALUE    N  NOTE
sniff_field-line         1 input        0  1 word   ab    1.00            220   21  order ambiguous: be, le | alt: word/ba 1.00, int/ab 1.00
```

`CONF` is the score of the chosen interpretation; `NOTE` explains constants,
ambiguity, a possible 32-bit pair and lists the next candidates. A constant
value never becomes `real` or a 32-bit tag: stimulate the process to get a
usable score. Only consecutive addresses can pair (`100`+`101`); two polled
registers with a gap stay two 16-bit fields. Discovery is read-only towards
the bus and works for Modbus TCP, RTU and ASCII because the synthetic tag shape
is protocol independent. `--report` writes the candidates as JSON.

### `tags`

`prism-dbg tags` prints the configuration tag universe without any transport:
every configured tag with its protocol/passport note, every alarm rule as an
`alarm` row, and a summary line. It works without a simulator or Control API.
With `--report <file>` it writes a JSON catalog containing `tags`, `alarms` and
config `findings`.

### `modbus`

`modbus` gives raw register/bit access over the transport the SUT uses.

Endpoint selection:

- `--modbus <host:port>` wins; unit id is `--unit` or `1`.
- `--device <name|path>` resolves a device from the instance Modbus
  configuration (numbered or legacy layout) or uses an explicit file/folder.
  Its `[[device]]` blocks supply transport, `host:port` and unit id; Prism
  defaults are port `502` and unit `1`. Tag-only files are skipped, and the
  selected path must describe exactly one TCP device.
- With neither flag, a bench `[modbus] listen` override wins when set;
  otherwise the command targets the only device of the Modbus configuration.
  Several devices are an error naming them. Wildcard listen hosts are mapped to
  loopback (`0.0.0.0` → `127.0.0.1`, `[::]` → `[::1]`).

Functions and values:

```sh
prism-dbg --device plc1 modbus read  1 0 8        # coils
prism-dbg --device plc1 modbus read  2 300 4      # discrete inputs
prism-dbg --device plc1 modbus read  3 0x10 8     # holding registers
prism-dbg --device plc1 modbus write 5 200 1      # one coil
prism-dbg --device plc1 modbus write 6 102 250    # one register
prism-dbg --modbus 127.0.0.1:502 --unit 3 modbus write 16 100 10,20,30
```

- `read 1|2` reads bits; `read 3|4` reads registers.
- `write 5|6` writes one coil or one register; `write 15|16` writes several
  coils/registers. Values may be space- or comma-separated.
- Coil values accept `0`/`1`, `true`/`false` and `on`/`off`.
- Register values accept the raw `u16` range and negative two's-complement
  values (`-32768..=65535`).
- Addresses and numeric values accept decimal, hexadecimal (`0x18`), binary
  (`0b11000`) and octal (`0o30`) literals, with optional `_` separators.

### `--report` formats

| Command | Report |
|---|---|
| `control <op>` | Pretty-printed JSON object with `ok`, `command` and the operation's data. |
| `modbus read/write` | Pretty-printed JSON with command, endpoint, unit id, function, address and registers or bits. |
| `tags` | Pretty-printed JSON catalog: tags, alarms, findings. |
| `watch` | JSON Lines, one sample object per tag per poll. |

A command that fails does not produce a report for `control`, `modbus` or
`tags`; those commands write the file only after a successful operation.
`watch` creates its file at start and appends samples as they arrive, so a run
that fails later keeps the samples already written. The interactive panel
ignores `--report`.

## Force, freeze, set and release

`set` is a real write: scale and limits are applied, and the confirmation
arrives after the physical write on a Prism core; a simulator, a virtual tag or
a Modbus slave-line tag applies it immediately (a slave-line tag has no poller
to execute a queued write). `force` replaces the value readers see without touching
the hardware: on a Prism core that includes scripts, alarms, compute blocks, the
OPC UA server and MQTT telemetry; on a simulator it changes the process image,
so the core reads the forced value over its normal device transport. `freeze`
is a force at the current effective value. `release` restores real samples.

```sh
prism-dbg control force io_controller.tank_level 9.5
prism-dbg control freeze io_controller.tank_temperature
prism-dbg control release io_controller.tank_level
prism-dbg control release_all
```

For headless commands, read the lifetime warning below: a CLI override does not
survive the process that created it. Use the interactive panel when the
override must stay active while you observe or operate the stand.

### Override ownership and lifetime

- Every Control API connection has one author: **`tcp:<peer>`** on both the
  Prism `[debug]` API and the simulator `[control]` API. Ownership is per
  connection, not per process id; reconnecting creates a new author.
- One connection owns a tag at a time. A second client that tries to force or
  freeze it gets
  `tag '<id>' is forced by another debugger (<owner>); release it there first`.
  The simulator's freeze message says "frozen"; the core uses the same "forced"
  wording for freeze and release. `release` by a non-owner is refused the same
  way.
- `release_all` releases only the caller's overrides, never another
  connection's.
- When a connection closes, the endpoint releases every override still owned by
  it. This applies to both APIs and covers a crashed panel as well as a normal
  quit.

**Headless `force`/`freeze` is connection-scoped.** Each
`prism-dbg control force …` invocation opens a TCP connection, performs the
override, prints the result and exits; the endpoint then releases the override
because the connection is gone. The override therefore does not persist after
the command returns, and a later `prism-dbg control release` (a new connection)
normally reports "not forced"; `release_all` in a fresh process releases `0`.
Use the interactive panel to hold an override while you inspect or actuate the
stand.

### Core-only override settings

Against a Prism core, `[debug]` controls override behaviour:

- overrides expire after `override_ttl_ms` unless released first (`0` = until
  released);
- every force/freeze/release is journaled to `audit_path`;
- with `stub_mode = true`, a command aimed at an overridden physical tag is
  acknowledged without a physical write.

The simulator has no TTL, audit journal or stub mode for overrides; its
overrides last for the connection and disappear at disconnect.

### Validation and alarm holds

- Boolean tags accept `0`/`1`; `prism-dbg` also accepts `true`/`false` and
  passes them as `1`/`0`. Other values are `wrong_type` for a bool tag.
- Values must be finite. Freeze on a tag with no numeric value fails.
- String tags cannot be forced on the core.
- License status tags are refused locally by the panel and by the core.
- Debug force/freeze is the highest display layer: it is allowed on a tag
  held by an active alarm and hides the alarm value for engineering work.
  Releasing the override reveals the alarm hold again. Debug `set` also passes
  the interlock and updates the stored/physical value, while readers keep
  seeing the alarm hold until it resets.

## Interactive panel

### Screens

`v` moves forward through the screen cycle and `Shift+V` moves back:

```text
Tags → Discover → Diagnostics → Simulators → Reload → History → Log → Tags
```

`Discover` is skipped in both directions unless the panel is connected to a
sniffer; if the sniffer stops while the screen is open, the panel returns to
Tags. `Esc` returns to Tags from Discover, Diagnostics, Simulators, Reload,
History and Log (on History, `Esc` clears an active journal filter first). `q`
and `Ctrl+C` quit everywhere.

There are no named presets or views, including a separate health view; the table
is one adaptive layout whose columns depend on the terminal width.

### Tags screen

Fixed columns: marker, `TAG`, `ROLE`, `VALUE` (with per-frame delta), `QUALITY`,
`AGE` and `FORCED`. The compact status columns keep their values whole
(`uncertain`, `120ms`, an override value) and `ROLE` keeps its full protocol or
area name (`virtual`, `discrete`) instead of being cut to a few characters:
when the console is too narrow, the optional `BINDINGS`, `OUT`
(OPC/MQTT/SQL sinks), `ACCESS`, `UNIT`, `ADDRESS` and `TYPE` columns are dropped
in that order, and only at extreme widths are `FORCED`, `AGE` and `QUALITY`
dropped. As the console widens the optional columns return; a longer
`BINDINGS` list only means more width is needed to show it in full.

The table uses colour to separate live data from the passport: `QUALITY` is
green/yellow/red/grey, `AGE` turns yellow/red for stale samples, overrides are
magenta, deltas are blue/orange and northbound sinks keep their token colours.
A bad or uncertain `VALUE` is red/yellow as well, while `ROLE`, `TYPE`,
`ADDRESS`, `UNIT`, `ACCESS` and `BINDINGS` are dimmed grey, and the column
header is dimmed too, so the live values and exceptions dominate the screen.
`ROLE` is `holding`/`input`/`coil`/`discrete` for polled Modbus tags,
`slave` for tags of a Modbus slave line, `virtual` for calculated tags and
`wasm` for device-plugin tags. Rows from the passive sniffer use `input` for
values read from the device and `output` for write requests; the note says
`sniffed`.

There is no `NOTE` column. The description and note details are shown on the
`selected:` line below the table and are searchable with `/`. They include the
config passport (`modbus input@10 word x0.1 ro`, `opc ns=2;s=…`, `virtual rw
float`), `calc <value>` for the value the engine computes under an override,
`held by <author>` for an active override, `= <text>` for a string value,
`not in sim: <reason>` / `awaiting sim` for configured tags, and `sim only` for
image tags absent from the configuration. The full value of the selected tag is
always repeated below the table in up to two wrapped rows (`value: …`): a
string verdict or command result stays readable, and a numeric value keeps its
full precision and per-frame delta even when the VALUE cell clips it.

#### Filter

`/` opens the filter prompt; `Enter` applies, `Esc` cancels. Tokens are
case-insensitive and whitespace-separated; all must match.

| Token | Matches |
|---|---|
| plain text | substring of the tag name, role or note |
| `dev:<text>` | device part of the tag id (before the first `.`) |
| `tag:<text>` | tag part (after the first `.`), also the text value |
| `proto:<text>` | transport/protocol or role column |
| `role:<text>` | role column |
| `type:<text>` | declared data type or note |
| `unit:<text>` | engineering unit or note |
| `access:<text>` | access mode (`ro`, `rw`, `wo`) |
| `qual:<text>`, `quality:<text>` | quality column |
| `src:<text>`, `source:<text>` | value source |
| `opc:<text>`, `node:<text>` | published OPC UA node or note |
| `note:<text>` | any note text |
| `val:<expr>`, `value:<expr>` | value comparison |

`val:` accepts `>N`, `>=N`, `<N`, `<=N`, `=N`, `N`, `N..M`, `..M`, `N..`, `nan`
(no value) and `num` (any value). An unknown `key:` falls back to a plain
substring, so text such as `ns=2;...` stays searchable.

`Space` marks the selected tag (`*`); marks survive filtering and row rebuilds.
`a` marks every visible tag and `A` clears the marks. `f`, `b`, `x`, `r` and
`s` act on all marked tags, or on the selected tag when nothing is marked.

`o` (or `Enter` with no byte-order preview pending on the selected/marked
tags) shows only the marked tags: mark a row, narrow the table with `/`, mark
another one, and press `o`. The view is a snapshot: releasing marks with
`Space` or clearing them with `A` does not hide the rows, and only `Esc`
restores all tags (and clears the search). Pressing `o` again while the view
is active adds newly marked tags to the existing set. After `Esc` the marks
are kept, so you can mark more tags and reopen the view extended with them.
The title reports `only N tags`.

#### Tag-screen keys

| Key | Action |
|---|---|
| `↑`/`↓`, `j`/`k`, `PgUp`/`PgDn`, `Home`/`End` | Move the selection |
| `Space` | Mark/unmark the selected tag |
| `a` / `A` | Mark every visible tag / clear marks |
| `/` | Filter |
| `f` | Force the selected/marked tags to a finite number (`Enter` applies) |
| `s` | Set the selected/marked tags; the write route is chosen per tag |
| `b` / `Shift+B` | Cycle the byte-order preview forward/backward (16/32-bit values, configured or frame-rule tags) |
| `e` | Select a frame-rule field's byte range over the last raw frame (`←`/`→` move, `Space` re-anchors, `Enter` applies, `Esc` cancels) |
| `E` | Edit `at\|start-end type mask shift` of one frame-rule tag with the exact prompt (`Enter` applies, `Esc` cancels) |
| `c` / `C` | Select a byte range and add a field to the selected frame rule / add a new frame rule |
| `d` / `D` | Delete the selected field (the last field is protected) / delete the whole rule |
| `o` | Show only the marked tags; the view stays until `Esc`, and `o` adds newly marked tags |
| `Enter` | Commit the byte-order preview(s) to `config/**` or `sniff.toml` |
| `Esc` | Clear the byte-order preview(s); otherwise restore all tags and clear the search after the show-only view |
| `x` | Freeze the selected/marked tags at their current values |
| `r` / `R` | Release the selected/marked tags / release all overrides owned by this panel |
| `p` | Pause/resume the scan loop (simulator; the Prism API answers `unsupported`) |
| `y` / `n` | Confirm / dismiss a staged configuration change |
| `v` / `Shift+V` | Next / previous screen |

The bottom legend is grouped and context-aware. Groups are `navigation:`,
`mark:`, `swap:`, `write:` and `sniff:`; every label ends with a colon and the
keys share a tab stop, so wrapped continuation lines start under the same key
column. `navigation:` and `mark:` are always shown. `swap:` and `write:` appear
only while a writable bench API is connected; `p pause` is listed only for the
simulator. `sniff: e/E/c/C/d/D` appears only on a `SNIFF` connection and only
when the selected or marked tag is a frame-rule tag. An offline or catalog
panel shows just navigation and marking. `y`/`n` are advertised by the reload
banner when a change is staged, not permanently.

`Enter` commits active byte-order previews on the Tags screen; with none
pending it reports that there is nothing to commit. `o` is the only show-only
key: it shows the marked tags and adds newly marked tags on later presses.
There is no tag action menu. `Enter` connects on the Simulators screen and
drills down on the History screen.

`f` needs a Control API; it does nothing useful in catalog mode or while the
configured endpoint is offline. `s` chooses its route per tag:

- the current Control API image knows the tag and its role is not
  `output`/`link` → `set` on that endpoint;
- an engine-produced tag (`output`/`link`) → the status line suggests `f`;
- a writable holding/coil register whose config access is not `ro` → native
  Modbus write;
- a configured virtual tag → the candidate that reports it as `virtual` (the
  bench only holds a copy);
- another tag missing from the current image → the first other candidate whose
  image knows it, and the panel switches to that endpoint.

With several marked tags, `Shift+S` parses the value for each tag's declared
type, picks the route per tag, and reports partial failures. `s` is always a
single-tag write, even when the table is filtered to marked tags.

#### Byte-order preview and commit

`b` and `Shift+B` cycle a display-only byte order for the selected/marked
Modbus register tags. 16-bit values (`word`, `int`) use `AB ↔ BA`; 32-bit
values (`dword`, `dint`, `real`, `float`) use `ABCD → CDAB → BADC → REV →
ABCD`. The first press steps away from the order currently configured for the
tag. The VALUE column shows the decoded value with a badge (`50 [CDAB]`,
`4660 [BA]`), and the selected line shows the raw values before and after the
swap plus the scaled result:
`swap [BA] raw 2090 (0x082A) -> 10760 (0x2A08) = 406.406`.

Nothing is written during the preview. The preview inverts the configured
conversion exactly as the core does (`raw = (value - offset) / scale`), so a
scaled tag whose engineering value is zero still shows its real register
bytes instead of `0x0000`. `Enter` commits each previewed tag's order into the
TOML file that declares the tag, preserving comments and the rest of the file:

- 16-bit `[AB]`/`[BA]` writes `byte_order = "be"`/`"le"`;
- 32-bit `[CDAB]`, `[BADC]`, `[REV]` writes `byte_permutation = [2, 3, 0, 1]`,
  `[1, 0, 3, 2]`, `[3, 2, 1, 0]` (`[ABCD]` writes `[0, 1, 2, 3]`).

After a successful `Enter` the committed tag's preview is cleared: the row
shows the live value (with the new order in its config passport) instead of
reinterpreting that value under the just-accepted order, and a second `Enter`
reports `no byte-order preview to commit`. `Esc` drops an uncommitted preview
without touching the configuration. When the watchers stage the reload for the
edited configuration, confirm it with `y` on the Tags screen; `y`/`n` act on
every reachable bench endpoint, so Prism and the simulator apply the same
accepted order together.

Only configured Modbus tags with a TOML source can use the `config/**` commit;
virtual tags, runtime-only tags, strings, booleans and other non-numeric types
are rejected by the status line. The preview is keyed by tag name, so it
survives polling and filtering.

A frame-rule tag (`[[frame_rule]]`, see the sniffer manual) instead carries the
last raw frame and its field metadata. `b` decodes those bytes under the
candidate order, and `Enter` writes `order = "..."` into the matching
`[[frame_rule.field]]` in `sniff.toml`, then calls the sniffer's `reload_rules`.
The next matching frame is decoded with the new order; no restart is needed and
the sniffer API remains read-only towards the bus. `e` opens a byte-range
selector over those raw bytes: `←`/`→` move the cursor, `Space` re-anchors the
selection, and `Enter` writes `at` with the configured type preserved when the
selected width matches (otherwise the width implies `u8`, `u16` or `u32`), then
reloads the rules. A visual range must be 1, 2 or 4 bytes; `E` is the escape
hatch for other layouts, and without raw bytes `e` falls back to that exact
prompt. `E` opens the `at type mask shift` prompt
prefilled with the selected range: for example `3 f32 0 0` or `5 u16 0x0F 4`.
Applying it writes `at`, `type`, `mask` and `shift`, keeps `order` valid for
the new width (and removes it for 8-bit fields), and reloads the rules.
`mask = 0` removes mask/shift; if the field lies outside the last frame, the
status line says so and the rule applies once a longer frame arrives. An
explicit `--sniff <file>` (or the standard instance layout) is required so the
panel knows which file to edit.

`c` first selects the new field's byte range on the raw frame with the same
`←`/`→` and `Space` controls, then opens `name at|start-end type mask shift`
prefilled with the selected range and inferred type (`value 0-3 u32 0 0`).
Without raw bytes it falls back to the text prompt with `value 0 u8 0 0`. The
offset may be a single byte (`3`) or an inclusive range (`3-6`), in decimal or
with a `0x` prefix; the range width must match the field type. `C` creates a
new rule from `name source protocol prefix len_min len_max`, prefilled from
the selected tag's rule/source/protocol when possible (`-` leaves source or
prefix unset,
`0 0` means no length limit); it starts with a default `value` field at offset
0, so the rule becomes observable immediately. Both write into `sniff.toml`
and call `reload_rules`. `d` deletes the selected field after `Enter`
confirmation (the last field is protected — delete the rule instead), and `D`
deletes the whole rule with all its fields.

### Discover screen

`v` from Tags opens the live version of the `discover` command. The screen is
only reachable while the tag endpoint is a connected `prism-sniff`; Prism and
the simulator have no synthetic register tags, so the panel skips it in the
cycle. The panel samples the sniffer's `word` register tags on every poll and
re-runs the inference over a 24-snapshot window (roughly 12 s at the default
0.5 s period). Rows appear after four samples. The columns are source, unit,
area, address, span, type, order, confidence, live value, sample count and a
note with alternatives. `↑/↓`, `PgUp/PgDn`, `Home/End`, `j`/`k` scroll;
`v`/`Shift+V` change screens; `Esc` returns to Tags. The screen is display-only
and does not write to the bus or to `config/**`.

### Diagnostics screen

Shows the endpoint's observability data: uptime, MQTT published/dropped,
accepted/rejected commands, per-device reads/writes/timeouts, poll timing and
online state. The alarm list has `STATE`, `PRIORITY`, `RULE`, `SOURCE TAG`,
`VALUE`, `QUAL`, `ACK` and `AGE` columns. The device table adds `CYCLE`,
`WAIT`, `READ`, `PUBLISH` and `LAG P99`: the full interval between successful
cycles, the actual pause between cycles (kernel hrtimer on Linux), the last
device read duration, the tag-publishing pass (store, registry, alarms) and
the 99th percentile of `cycle − poll_interval_ms` over a rolling window of
the last 256 completed cycles. `CYCLE` and `LAG P99` show the whole loop,
`READ` isolates the device I/O and `WAIT` the timer overshoot: a high cycle
with a low read points at scheduling, a high read points at the device. Because
the poller sleeps **after** the work, `LAG P99` is effectively the per-cycle work
overrun, not a fixed-rate timer error: raising `poll_interval_ms` alone does
does not reduce it. `-` means virtual/service/slave-line devices, fewer than
two measured cycles, or an older core. On a Prism connection the screen
also shows process memory (working set, commit, active private) and OS handles;
a simulator endpoint shows `core metrics: not available (simulator endpoint)`.
Configured alarm rules and active runtime-only alarms are listed together; the
`RUNTIME` separator is not selectable.

`Tab` toggles the focus between the ALARMS and DEVICES lists. The other list
keeps its cursor and position. `Esc` returns to Tags; `Shift+V` moves to the
previous screen (Tags).

| Key | Action |
|---|---|
| `Tab` | Switch ALARMS ↔ DEVICES |
| `↑`/`↓`, `j`/`k`, `PgUp`/`PgDn`, `Home`/`End` | Move the cursor in the focused list |
| `Esc` | Back to Tags |
| `Shift+V` | Previous screen |

### Simulators screen

The screen lists bench services: `prism-sim` and `prism-sniff` processes that
own a bench API. Each writes a presence file —
`<instance>/data/simulators/sim-<name>-<pid>.json` or
`<instance>/data/sniffers/sniff-<name>-<pid>.json`. The debugger reads both,
probes every endpoint with a `stats` request and lists the result, so a running
sniffer is visible even when it was started with a non-standard config and is
not one of the debugger's configured candidates. Online presence also feeds
the `LINK` badge (`PRISM+SNIFF+SIM`). There is no refresh key: presence is
re-read and probed every 2 seconds. Duplicate files for one endpoint (a process
killed before its graceful exit, then restarted with a new pid) collapse into
one row: the live process wins, otherwise the newest `started_ms` is kept.

| Column | Meaning |
|---|---|
| `STATUS` | `online` (bench API answered `stats`) or `offline` |
| `SERVICE` | `sim:<name>` or `sniff:<name>` |
| `ROLE` | description, falling back to the name |
| `BENCH API` | Endpoint the debugger talks to |
| `DEVICES` | Device modules served (simulator) or observed sources (sniffer) |
| `TAGS` | Size of the process image (simulator); `-` for a sniffer |
| `MODBUS` | Modbus endpoint(s) served by a simulator; `-` for a sniffer |

Columns adapt to the width: 120+ columns show all seven; 90–119 drop `DEVICES`;
below 90 only `STATUS`, `SERVICE`, `ROLE` and `TAGS` remain. Long values are
cut with `…` so a cell cannot push the next column out of line.

The line under the table describes the selected row: full role, endpoint,
`unreachable: <error>` when offline, pid, uptime, and the last three path
components of the profile. `Enter` on an online row reconnects the panel to that
simulator or sniffer; the candidate list becomes the online bench services and
`v`/`Shift+V` keep cycling screens. For a sniffer, the panel also adopts that
process's config path for frame-rule commits. On an offline row the status line
shows the probe error.

| Key | Action |
|---|---|
| `↑`/`↓`, `j`/`k`, `Home`/`End` | Select a row |
| `Enter` | Connect to the selected online simulator |
| `Esc` | Back to Tags |
| `Shift+V` | Previous screen (Diagnostics) |

### Reload screen

Shows the staged configuration plan or the last reload result reported by the
current endpoint: changed files, steps, and whether a full rebuild is required.
The bottom banner on the Tags screen also announces a pending or failed change.
Keys:

| Key | Action |
|---|---|
| `p` | Re-poll the endpoint and refresh the plan |
| `y` | Apply the plan (`reload_confirm`); granular where possible, full rebuild when required |
| `r` | Request a full reload (Prism only, see below) |
| `n` | Discard the pending plan (`reload_reject`); the running system keeps working |
| `↑`/`↓`, `PgUp`/`PgDn`, `Home`/`End` | Scroll the plan |
| `Esc` | Back to Tags |
| `Shift+V` | Previous screen |

`y` and `n` are the same confirm/dismiss pair as on the Tags screen; they
confirm or dismiss the staged plan on every reachable endpoint (for example
both Prism and the simulator), applying the simulator first so wire registers
and the core decoder switch together. `r` writes
the Prism service command
`system.reload = 1`, which schedules a full reload on the core. The simulator
image has no `system.reload` tag and its Control API has no `reload_full`
operation, so `r` reports an error there. On a Prism connection the core debug
API also accepts a direct `reload_full` operation, but `prism-dbg` does not
expose it as a CLI command.

### History screen

The alarm journal is the CSV file configured by `[alarms] history_path`
(`config/00_core/00_app.toml`). The path is resolved from the `config/`
directory; the standard instance uses `../data/alarms.csv`. If the key is
absent, the core default `alarms.csv` next to `config/` applies; without an
`app.toml`, `data/alarms.csv` is tried, then `config/alarms.csv`. If the key is
empty, the journal is disabled; if the file does not exist yet, the screen says
so and waits for the first transition.

Each record is `timestamp_ms,device,tag,active,value,priority,message`. The
panel reads the file when its size or modification time changes, keeps the
newest 2 000 transitions in memory, and follows rotation. Only **RAISE** and
**CLEAR** transitions are journaled; acknowledgements are not written to this
file.

The screen opens in **summary** mode: one row per source with the latest event,
priority, transition count, last time and message. `a` switches to the full
timeline (newest first: time, event, priority, source, value, message).

| Key | Action |
|---|---|
| `↑`/`↓`, `j`/`k`, `PgUp`/`PgDn`, `Home`/`End` | Move the highlighted row |
| `a` | Toggle summary / full timeline |
| `/` | Filter: `source:`/`dev:`/`tag:`, `priority:`, `event:raise`/`event:clear`, or plain text over source, priority, event and message |
| `Enter` | Drill into the selected source: sets `source:<device.tag>` and switches to the full timeline |
| `c` | Truncate the live journal after confirmation; rotated `alarms.csv.N` archives are left untouched |
| `Esc` | Clear the filter; with no filter, return to Tags |

### Log screen

The Log screen prefers the in-memory ring served by the Prism debug API
(`logs`: newest 2 000 records / 1 MiB, incremental by sequence). No log file is
needed; a flash-based stand can set `[logging] file_enabled = false`. For a
simulator endpoint or an older core without the `logs` operation, the screen
falls back to the file tail configured by `[logging] file_path` (default
`logs/prism.log`; an older core's newest `logs/app_*.log`). File tails are read
from the end in 256 KB chunks and pick up rotation.

Long records wrap under the message column. Levels use the console palette
(`ERROR` red, `WARN` yellow, `INFO` green, `DEBUG` cyan, `TRACE` magenta).

`w`/`Shift+W` cycle the `prism` (core) log and one window per WASM module
(`compute:<id>`, `device:<id>`, `ml:<id>`, `report:<id>`). Plugin records live
in the in-memory ring only: they never enter the core file/console log, so the
LOG screen keeps working with `[logging] file_enabled = false`. A window appears
from the first `host.log` record of that module; plugin hosts also write
lifecycle records (`plugin loaded`, `plugin connected`) under the same target
with the `[<id>]` prefix. Device-plugin startup failures are reported there
too, so an absent serial adapter still creates a `device:pamas_s40` window with
the error. `DEBUG` records are hidden by `[logging] level = "info"`; raise the
level to `debug` for per-poll and per-byte protocol lines.

| Key | Action |
|---|---|
| `↑`/`↓`, `j`/`k`, `PgUp`/`PgDn` | Scroll |
| `Home` | Oldest retained record |
| `End` | Return to the live tail |
| `w` / `Shift+W` | Next / previous window (`prism` + WASM modules) |
| `v` / `Shift+V` | Next / previous screen |
| `Esc` | Back to Tags |

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success, including `--help` and `--version`. |
| `1` | A command failed: Control API error response, or a Modbus exception response. |
| `2` | Usage, transport or local error: unknown command/option, missing argument, unreachable endpoint, no terminal for the panel, unreadable report path. |

Option and argument parse errors print the full help to stderr. Command-level
usage errors print a one-line usage message. `--help` prints the help to stdout
and exits `0`.
