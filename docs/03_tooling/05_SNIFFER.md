# `prism-sniff` — passive bus sniffer and transparent relay

`prism-sniff` observes a field bus and decodes the traffic in the console
without linking the core. It understands Modbus RTU/ASCII/TCP, S7comm, OPC UA
and MQTT itself. A serial tap is read-only; a TCP proxy is a byte-for-byte relay
so Prism keeps working while every frame is decoded.

The recommended mode when Prism already owns a COM port or a TCP session is
`kind = "prism"`: the sniffer subscribes to Prism's read-only traffic mirror and
never opens the device itself. See [Prism traffic mirror](#prism-traffic-mirror).

The sniffer is a **line console**, not a full-screen application. Each event is
one line, coloured with ANSI escapes when the output is a terminal, and raw hex
can be printed below it. Output can therefore be redirected, piped or captured
by a service manager.

## Running

```sh
prism-sniff                                      # use sniff.toml found automatically
prism-sniff --config sniff.toml                  # explicit config
prism-sniff --config sniff.toml --list           # print sources and exit
prism-sniff --config sniff.toml --check-config   # validate and exit
prism-sniff --config sniff.toml --source rs485-main
prism-sniff --config sniff.toml --record
prism-sniff --config sniff.toml --record-jsonl --marker-file steps.txt
prism-sniff --init                               # write sniff.toml next to the tool
prism-sniff --init --config sniff.toml --force   # overwrite a specific file

# Observed tags in the debugger (a running Prism is not required)
prism-sniff --config sniff.toml
prism-dbg --sniff sniff.toml
```

### How the config is found

Without `--config`, the tool tries:

1. `sniff.toml` next to the executable;
2. `sniff.toml` in the current directory.

It does not search parent directories. If neither file exists, it prints an
error with the `--init` hint and exits with code 2. The tool never creates a
config by itself; only `--init` writes one.

`--init` writes the built-in commented template (a serial tap placeholder on
`COM4`), creates missing parent folders, and refuses to replace an existing file
without `--force`. Edit the example source before the first real run.

### Options

| Option | Meaning |
|---|---|
| `-c, --config <file>` | Sniff config file. |
| `-s, --source <name>` | Run only this `[[source]]`; repeatable. Unknown names are an error. |
| `--list` | Print the configured sources and exit. |
| `--check-config` | Validate the config and exit. `--check` is an alias. |
| `--init` | Write the commented config template and exit. |
| `--force` | Allow `--init` to overwrite an existing file. |
| `--no-color` | Disable ANSI colours. `NO_COLOR` is also honoured and always wins. |
| `--record` | Start a recording immediately, using `[log] format` (`text` by default). |
| `--record-jsonl` | Start a JSONL recording immediately; implies `--record` and overrides `[log] format`. |
| `--record-dir <dir>` | Recording folder; does not start a recording by itself. |
| `--marker-file <file>` | Watch a file; every complete non-empty line becomes a marker event. |
| `--no-hotkeys` | Do not capture Ctrl+R/F2/F3/Ctrl+C/Ctrl+Q (services, pipes, scripts). |
| `-h, --help` | Print usage. |
| `-V, --version` | Print the version. |

`--list` and `--check-config` load and validate the config but open no port.
`--list` prints one row per selected source with `SOURCE`, `KIND`, `MODE`,
`PROTOCOL` and `ENDPOINT`; `--check-config` prints
`config ok: <n> source(s) in <path>`.

### Exit codes

| Code | Meaning |
|---|---|
| `0` | Normal exit, `--list`, `--check-config`, `--init`, and Ctrl+C/Ctrl+Q. Also used when some sources failed but at least one ran. |
| `1` | Every selected source failed to start or run. |
| `2` | Usage, config or `--init` error (unknown option, missing config, parse/validation failure, unknown `--source`, existing file without `--force`). |

## Configuration

```toml
[log]
timestamp = "local"   # local | utc | mono | none
hex = true            # print raw bytes under every decoded event
hex_limit = 64        # maximum bytes in that raw line (minimum 8)
color = "auto"        # auto | always | never (NO_COLOR is honoured)
raw = true            # print frames no decoder understood
record_dir = "log"    # relative to the prism-sniff binary directory
format = "text"       # text | jsonl

[tags]
map = "auto"          # auto | synthetic | off
stale_ms = 5000       # after this age a tag is shown as uncertain
forget_ms = 600000    # after this age the tag disappears
max = 4096            # oldest tags are evicted beyond this limit
prefix = "sniff"      # generated ids: sniff_<source>.<unit>.<area>.<addr>

[control]             # optional read-only endpoint for prism-dbg
listen = "127.0.0.1:7300"
# token = "..."       # required for a non-loopback listen
```

`timestamp = "local"` is the full local date and time with milliseconds;
`"utc"` uses UTC, `"mono"` seconds since start, `"none"` removes the prefix.
`color = "auto"` colours only a terminal; `--no-color` and `NO_COLOR` force
colours off. `raw = false` hides info-level unparsed frames from the console
(warnings and errors still print). `record_dir` must not be empty.

### Tags and the bench API

Decoded Modbus read responses and write requests become observed tags.
With `tags.map = "auto"` the sniffer reads the instance `config/**` (when the
config is found under the standard `devtools/sniffer/` layout) and uses the
real `device.tag` ids, `scale` and `data_type`. Addresses that no configured
tag covers stay available under a synthetic id:

```text
sniff_rs485-main.1.holding.10
sniff_rs485-main.1.coil.3
```

Configured tags suppress the synthetic duplicate for the same address. With
`kind = "prism"`, maps are matched by the Prism device name carried by each
record; every configured Modbus device is eligible unless `source.device`
narrows it. Writes are marked as `output`, read responses as `input`. A tag
older than `stale_ms` is shown as `uncertain`; after `forget_ms` it disappears.
A `source.device` key disambiguates a bus that several configured devices share. `scale`,
`data_type` and `byte_permutation` are applied; `offset`, `word_order` and
`byte_order` are not (the same limitation as the simulator's derived map).

`[control]` starts a read-only JSON Lines endpoint compatible with the
simulator bench API / core `[debug]` API:

- `list` — all observed tags with value, role, quality, data type and age;
- `get` — one tag;
- `stats` — uptime, decoded frames, sources and tag count;
- `logs` — the recent console events, so the debugger LOG screen works too;
- `rules` — the compiled `[[frame_rule]]` maps (read-only);
- `reload_rules` — re-read `sniff.toml` and recompile the frame maps after the
  debugger committed an `order`. It never touches the bus;
- `set`/`force`/`freeze`/`release` — `unsupported`: the sniffer is an observer.

The endpoint is read-only towards the bus. `reload_rules` is the only
mutation: it re-reads this tool's own `sniff.toml` after a debugger commit and
never opens a device or writes a tag. Loopback listeners work without a token;
a non-loopback `listen` requires `token` (at least 16 bytes), matching the core
`[debug]` rules. `prism-dbg` reads the standard
`devtools/sniffer/sniff.toml` automatically or accepts `--sniff <file>`.

While the bench API is listening, the sniffer also publishes
`<instance>/data/sniffers/sniff-<name>-<pid>.json`. `prism-dbg` lists it in the
Simulators screen next to simulators, probes the endpoint and can connect
read-only; this finds a running sniffer even when it uses a non-standard config
file. The presence file is removed on a graceful exit.

A config must contain at least one `[[source]]`; source names must be unique.
A blank name is replaced with `source-1`, `source-2`, and so on. Unknown keys are
rejected.

### Source keys

| Key | Default | Applies to |
|---|---|---|
| `name` | `source-N` | All; printed in every log line. |
| `kind` | required | `serial`, `tcp` or `prism`. |
| `device` | auto | Optional configured device this bus carries; disambiguates the tag map. For `prism`, restricts configured tags to that device. |
| `mode` | `tap` (serial), `proxy` (tcp; `connect` when only `address` is set), `mirror` (prism) | `tap`, `proxy`, `connect` or `mirror`. |
| `protocol` | `auto` | `auto`, `modbus-rtu`, `modbus-ascii`, `modbus-tcp`, `s7`, `opc-ua`, `mqtt`, `raw`. |
| `port` | required (serial) | Serial port, e.g. `COM7` or `/dev/ttyUSB0`. |
| `baud` | `9600` | Serial, 1..4,000,000. |
| `data_bits` | `8` | Serial, 5..8. |
| `parity` | `none` | Serial: `none`, `even` or `odd`. |
| `stop_bits` | `1` | Serial: 1 or 2. |
| `flow` | `none` | Serial: `none`, `software` or `hardware`. |
| `peer` | none | Serial proxy, informational: the other end of the virtual pair, opened by Prism; ignored elsewhere. |
| `target` | none | Required for a serial proxy (real device port) and for a TCP proxy (real TCP endpoint). |
| `listen` | required (tcp proxy) | Local bind address, e.g. `127.0.0.1:1502`. |
| `address` | required (tcp connect, prism) | Remote monitor endpoint for TCP, or the Prism `[mirror] listen` endpoint for `kind = "prism"`, e.g. `127.0.0.1:7301`. |
| `token` | none | Shared token for `kind = "prism"`; must match Prism `[mirror] token`. |
| `crc` | `off` | Serial and prism RTU framing: `auto` or an explicit variant (`modbus`, `ccitt`, `xmodem`, `x25`, `crc8`, `lrc`, `xor`). Probes unknown binary framing at a frame boundary. |
| `idle_ms` | `20` | Frame gap to settle incomplete traffic; `"auto"` or `0` = derive from baud and adapt (TCP uses 20 ms). Maximum 10000. |
| `reconnect_ms` | `2000` | TCP connect retry delay; must be > 0. |
| `connect_timeout_ms` | `3000` | TCP connect timeout; must be > 0. |

Validation rules:

- serial requires `port`; a serial **tap** must not set `target`; a serial
  **proxy** requires `target` and it must differ from `port`;
- `kind = "tcp"` `mode = "proxy"` requires `listen` and `target` and rejects
  `address`;
- `kind = "tcp"` `mode = "connect"` requires `address` and rejects
  `listen`/`target`;
- `kind = "prism"` requires `address` and rejects `port`, `listen`, `target` and
  `peer`; only `mode = "mirror"` is accepted;
- `mode = "tap"` is only valid for serial, `mode = "connect"` only for TCP and
  `mode = "mirror"` only for `kind = "prism"`;
- a serial source accepts only `auto`, `modbus-rtu`, `modbus-ascii` or `raw`;
- `crc` probing is available on serial and `kind = "prism"` sources; a TCP
  stream rejects it because its framer is length-based.

For `kind = "tcp"`, `port`, `baud`, `data_bits`, `parity`, `stop_bits`, `flow`
and `peer` are serial settings and have no effect. Use `listen`/`target` for a
proxy and `address` for a monitor connection.

The mode is inferred when omitted: serial is a tap; TCP with only `address` is a
connect (read-only monitor); any other TCP source is a proxy, which then needs
`listen` and `target`; `kind = "prism"` is always a mirror.

## Sources and modes

| Source | Mode | Behaviour |
|---|---|---|
| `kind = "serial"` | `tap` | Dedicated listen-only adapter on the same bus. The tap path only reads; it never writes a byte. |
| `kind = "serial"` | `proxy` | Inline relay through a virtual COM pair. The sniffer opens `port` (its side) and `target` (real device); Prism opens `peer`. Bytes are forwarded unchanged in both directions. |
| `kind = "tcp"` | `proxy` | Transparent relay. Prism connects to `listen`; the sniffer connects to `target`, accepts several clients (one worker per connection) and logs both directions. |
| `kind = "tcp"` | `connect` | Read-only connection to a serial-gateway monitor port or a switch SPAN stream. Reconnects every `reconnect_ms`. |
| `kind = "prism"` | `mirror` | Subscribes to Prism's `[mirror]` and decodes a copy of the traffic Prism already exchanges with its devices. Never opens the device; reconnects every `reconnect_ms`. |

A minimal passive serial tap:

```toml
[[source]]
name = "rs485-main"
kind = "serial"
mode = "tap"
protocol = "auto"     # auto | modbus-rtu | modbus-ascii | raw
port = "COM7"
baud = 19200
parity = "even"
idle_ms = "auto"      # derive the gap from the line speed and adapt
# data_bits, stop_bits and flow use their defaults
```

A TCP proxy in front of a Modbus TCP PLC:

```toml
[[source]]
name = "plc"
kind = "tcp"
mode = "proxy"
protocol = "auto"     # auto | modbus-tcp | s7 | opc-ua | mqtt | raw
listen = "127.0.0.1:1502"
target = "192.168.0.10:502"
```

A serial-gateway monitor connection:

```toml
[[source]]
name = "plc-monitor"
kind = "tcp"
mode = "connect"
protocol = "modbus-rtu"   # the gateway forwards serial bytes
address = "192.168.0.50:4001"
reconnect_ms = 2000
```

An inline serial relay through a virtual COM pair:

```toml
[[source]]
name = "com-inline"
kind = "serial"
mode = "proxy"
protocol = "auto"
port = "COM5"          # sniffer side of the virtual pair
target = "COM3"        # real device port
peer = "COM4"          # Prism opens this end (informational)
baud = 9600
parity = "none"
```

The virtual pair is created with a tool such as com0com (Windows) or socat
(Linux). Both ends must use the same line settings. This mode is not passive:
the sniffer is in the path, but Prism keeps working.

### Prism traffic mirror

When Prism already owns the COM port or the TCP session, the safest way to
observe it is Prism's own mirror. Enable it in `config/00_core/00_app.toml`:

```toml
[mirror]
enabled = true
listen = "127.0.0.1:7301"
# token = "replace-with-a-long-random-string"  # required outside loopback
```

and subscribe from `sniff.toml`:

```toml
[[source]]
name = "prism-mirror"
kind = "prism"
address = "127.0.0.1:7301"
token = "replace-with-a-long-random-string"   # same as [mirror] token
protocol = "auto"     # auto follows each stream; raw forces hex only
#device = "energy_meter"   # optional: only this device's configured tags
```

Prism remains the only owner of every device connection. The sniffer never
opens a port or a device TCP session; it receives raw chunks after Prism has
already read or written them. This makes the mirror safe to run next to a live
process:

- it is **off by default**; enabling it does not change polling;
- no subscriber, a slow subscriber, a full queue or a broken subscriber socket
  only drops copies (Prism reports `dropped` records), never device traffic;
- a mirror bind or configuration error leaves the transports untouched and only
  disables the mirror;
- the sniffer sources are passive: a mirror failure cannot mark a device
  offline, trigger a reconnect or write a tag.

Each record carries Prism's monotonic `t_us`, the direction (`tx` = Prism wrote
to the device, `rx` = read from it), a stable `stream` id per connection and the
transport `protocol`. The sniffer frames and decodes those chunks with the same
decoders as a local tap, so RTU idle gaps, CRC re-sync and future request/
response timing use the bus clock, not the sniffer's wake-up latency. If Prism
restarts and the clock moves backwards, the affected stream state is reset.

Mirrored protocols today are Modbus TCP, RTU and ASCII. S7, OPC UA, MQTT and
Modbus slave/server lines are not mirrored yet; observe those with a TCP
proxy/monitor port or a serial tap for now.

### Protocol detection

`protocol = "auto"` detects the protocol from frame signatures and from
well-known ports: 102 S7comm, 502 Modbus TCP, 1883/8883 MQTT, 4840 OPC UA. A
port hint is only a fallback when the first bytes are ambiguous.

TLS detection is also a fallback for `protocol = "auto"` only. An explicit
`modbus-tcp`, `s7`, `opc-ua` or `raw` source never switches to TLS, and a
Modbus/S7/OPC UA port hint protects an `auto` source as well. This matters
because a valid Modbus transaction id `0x1603` starts with the same three
bytes as a TLS handshake record; before this rule such a frame could turn the
whole stream into encrypted records.

A `kind = "prism"` source does not need port hints: every record carries the
protocol that Prism used. `protocol = "raw"` forces hex output; any other value
only applies when the record names an unknown protocol.

A serial source can only auto-detect Modbus RTU/ASCII. For a serial gateway that
carries Modbus RTU/ASCII over TCP, set `protocol = "modbus-rtu"` or
`"modbus-ascii"` explicitly: the frame boundary there is the idle gap, not a
length field. MQTT is decoded on TCP proxy/connect streams; it is rejected on a
serial source. The sniffer never subscribes to a broker — it observes an
existing MQTT connection.

Decoded out of the box:

- **Modbus RTU/ASCII/TCP** — unit, function, addresses/counts, register and bit
  values, CRC-16/LRC, exceptions;
- **S7comm** — TPKT/COTP, setup communication, read/write variable with DB/area
  addresses, response data values, upload/download, PI services;
- **OPC UA** — HEL/ACK/OPN/MSG/CLO/ERR, the secure-channel envelope,
  Read/Write/Browse, CreateSession, subscriptions, monitored items, Publish,
  Call, ServiceFault and common DataValue variants (bodies of
  `SecurityPolicy#None`);
- **MQTT 3.1/3.1.1/5** — CONNECT/CONNACK, PUBLISH with topic/QoS/payload,
  SUBSCRIBE/SUBACK, acknowledgements, PING and DISCONNECT;
- unknown protocols as printable `text` or `raw` hex; MQTT over TLS and
  encrypted OPC UA are shown as TLS records/envelopes without decryption.

### Framing, CRC probing and timing

For serial traffic the framer knows the nominal line timing: one character is
11 bits (start + 8 data + parity/stop), `t1.5` and `t3.5` follow from the baud
rate. Modbus RTU is still split by its CRC first, so a complete frame prints
immediately and coalesced frames are cut correctly; the idle gap remains the
fallback for incomplete, corrupt, ASCII and unknown traffic.

A host read returns chunks, not per-byte wire timestamps. The sniffer therefore
subtracts the time the previous chunk occupied on the wire and treats the rest
as silence. When that estimate is anomalous, the decoded line says so:

```text
... read_holding ... crc=ok t15=3.24ms
... read_holding ... crc=ok gap=2.10ms
```

`t15=` marks an intra-frame chunk gap above 1.5 characters; `gap=` marks a
short inter-frame silence (between `t1.5` and `t3.5`). Normal gaps stay quiet.
These are estimates: a USB adapter that delivers a whole frame at once cannot
show intra-character timing, and neither can a Prism mirror (see below).

With `crc = "auto"` (or an explicit variant) the framer also helps with an
unknown binary protocol. At a real frame boundary it slides the start by one
byte and accepts a span only when the trailing check value matches:

```toml
[[source]]
name = "unknown-bus"
kind = "serial"
port = "COM7"
baud = 19200
protocol = "raw"
crc = "auto"
```

Variants include their wire byte order, because a polynomial alone does not
define a frame: `modbus` (CRC-16, little-endian), `ccitt`/`ccitt-false` and
`xmodem` (CRC-16, big-endian), `x25` (CRC-16, little-endian, final XOR), `crc8`,
`lrc` and `xor`. `auto` probes the CRC-16 family only: an 8-bit trailer matches
random noise too often to auto-frame safely. After three consistent hits the
console announces `crc auto-detected: <variant>`. Frames found this way are
shown as `crc=<variant>` events with hex; they are not decoded into tags yet.
Noise before a frame becomes `resync: dropped N byte(s) before crc frame`.

Probing is deliberately boundary-only: it runs after the idle gap (and, in
`idle_ms = "auto"`, after the late-tail rescue window), never in the middle of
a frame that is still arriving.

### Field rules for unknown frames

A `[[frame_rule]]` turns byte ranges of an event into synthetic tags. It works
on CRC-probed frames, on `raw`/`text` traffic and even on decoded protocols if
you need a field the decoder does not expose:

```toml
[[frame_rule]]
name = "pamas"
protocol = "text"      # any | crc | crc-ccitt-false | raw | text | <name>*
prefix = "02 10"      # optional first bytes
len_min = 8
len_max = 80

  [[frame_rule.field]]
  name = "measure"
  at = 3                # byte offset inside the frame
  type = "f32"          # u8 | i8 | u16 | i16 | u32 | i32 | f32
  order = "abcd"        # ab|ba (16-bit), abcd|cdab|badc|dcba (32-bit)
  scale = 1.0
  bias = 0.0
```

Rule and field names are required: the tag id and the debugger commit address
them by name. `source` (when set) matches the log source: the configured source
name for a serial/tcp tap, or the Prism device name carried by mirror records.
This produces `sniff_<source>.pamas.measure`, with the usual `role = input`,
quality and age handling. Fields that fall outside the current frame are
skipped, so one rule can cover several frame lengths. `mask`/`shift` extract a
bitfield before `scale`/`bias`; `data_type` overrides the displayed type.

`order` uses exactly the labels of the debugger's byte-order preview:
`ab` is big-endian 16-bit, `ba` is byte-swapped, `abcd` is big-endian 32-bit,
`cdab` swaps words, `badc` swaps bytes inside words and `dcba` reverses all
four bytes. The sniffer names the frames it finds by CRC as `crc-<variant>`
(e.g. `crc-ccitt-false`), which is what `protocol` matches.

### How this interacts with the debugger's byte-order swap

`prism-dbg` `b`/`Shift+B` cycles the preview and `Enter` commits the order.
The panel picks the commit target from the tag:

- a normal configured tag is written into `config/**` (the existing `swap.rs`
  path);
- a frame-rule tag carries its raw bytes and field metadata in the Control API
  image, so the preview decodes those bytes under the candidate order. `Enter`
  writes `order = "..."` into the matching `[[frame_rule.field]]` and calls
  `reload_rules`; the next matching frame is decoded with the new order, no
  restart needed.

The labels are the same in both paths: `ab`, `ba`, `abcd`, `cdab`, `badc`,
`dcba`. The sniffer Control API stays read-only towards the bus
(`set`/`force`/... answer `unsupported`); `reload_rules` only re-reads its own
TOML.

Press `e` on a frame-rule tag to select its byte range visually: `←`/`→` move
the cursor, `Space` re-anchors the selection and `Enter` applies `at` (keeping
the field type when the selected width matches, otherwise inferring `u8`,
`u16` or `u32`). A visual range must be 1, 2 or 4 bytes; without raw bytes,
`e` falls back to the exact prompt. Press `E` for the exact layout prompt,
prefilled with the selected range and `at type mask shift`, for example:

```text
3 f32 0 0          # float at byte 3, no mask
5 u16 0x0F 4      # bits 4..7 of the 16-bit value at byte 5
2 u8 0 0           # one byte at offset 2
```

`E` accepts `at` in decimal or `0x..`, keeps `order` valid when the type
width changes (16-bit `ab`/`ba`, 32-bit `abcd`/`cdab`/`badc`/`dcba`), removes
`order` for 8-bit fields and removes `mask`/`shift` when the mask is `0`.
`Enter` writes the keys into `sniff.toml` and reloads the rules; `Esc` cancels.
If the field lies outside the last frame, the status line says so and the rule
applies once a longer frame arrives.

The panel can also grow or shrink the rule without opening the file. `c` first
selects the new field's byte range with the same cursor controls, then opens
`name at|start-end type mask shift` prefilled with the range and inferred type
(`value 0-3 u32 0 0`); without raw bytes it falls back to `value 0 u8 0 0`.
The offset is a single byte (`3`) or an inclusive range (`3-6`), decimal or
with a `0x` prefix, and the range width must match the type. `C` adds a rule with
`name source protocol prefix len_min len_max`, prefilled from the selected tag
(`-` leaves source/prefix unset, `0 0` removes the length limits); the new rule
gets a default `value` field at offset 0, so a tag appears on the next matching
frame. `d` deletes the selected field after confirmation (the last field is
protected), `D` deletes the rule and all its fields. Every action writes
`sniff.toml` and calls `reload_rules`; an offline sniffer keeps the file change
and applies it on the next start.

If the same point is both a configured tag and a frame rule, you get two
different ids. Pick one: keep the rule for reverse engineering, or move the
discovered address into `config/**` and use the normal swap commit.

For a quick manual comparison, you can also declare two fields with the same
`at` but different names and orders (`measure_ab`/`ab`, `measure_ba`/`ba`);
both tags appear live and you keep the plausible one. The interactive preview
now does the same without editing the file first.

### Mirror timing limits

Reading through Prism does not change the bytes or the frame boundaries, so
CRC framing, resynchronisation and CRC-variant detection work exactly as on a
local tap. Prism copies a chunk after its own read/write completes and stamps
it with a monotonic `t_us`; the sniffer then subtracts the chunk's wire time
before treating the rest as silence.

The limit is timestamp resolution, not correctness:

- `t3.5` boundaries and CRC checks use real gaps and check values, so they are
  reliable;
- intra-frame `t1.5` estimates are only as good as the driver's chunking. If
  Prism's serial driver delivers a whole frame in one read, no per-character
  timing exists to recover;
- request/response times (RTT), poll periods and timeouts are visible at
  chunk granularity, which is enough for bus reverse-engineering but not for
  microsecond-level wire measurements. Use a hardware tap with driver/hardware
  timestamps if that precision matters.

Prism mirrors only the traffic it performs itself. Other masters, devices it
does not poll, or a line where Prism is not the active client stay invisible:
add a physical tap, a gateway monitor source or a TCP proxy alongside the
mirror. The sniffer can run all of them in one `sniff.toml`.

### Tags outside the Prism config

The tag map never depends on Prism being configured for a point. Every decoded
Modbus read response and write request becomes a tag, and addresses missing
from `config/**` are exposed synthetically:

```text
sniff_unknown-bus.1.holding.42
```

`[tags] map = "synthetic"` disables the config lookup entirely if the instance
config should not influence names at all; `off` disables tag creation. The
Prism config only adds the real `device.tag` id, `scale`, `data_type` and
`byte_permutation` where an address is already known.

Frames recovered by CRC probing are events until a `[[frame_rule]]` matches
them; then the declared fields become synthetic tags as described above. A
frame with no matching rule stays visible as `crc-<variant>` hex, which is the
starting point for writing the rule.

A mirror cannot reveal a device Prism never polls. For an unconfigured device
on the same physical line, use a tap or a proxy; for a device on another
network, add its own source. The mirror and those sources coexist in one
process.

### Windows COM ports

Windows COM ports are exclusive-use: an already-open port cannot be read by a
second process, even read-only. Use the Prism mirror (`kind = "prism"`), a
second RS-485 listen-only adapter, the monitor port of a serial gateway
(`mode = "connect"`), or the inline virtual-pair relay (`mode = "proxy"`). If
opening the port fails, the error message lists these alternatives.

## Console output

Every event is one line:

```text
2026-11-19 14:02:31.412 [rs485-main] REQ modbus-rtu unit=1 read_holding addr=10 count=4 crc=ok
    raw 01 03 00 0A 00 04 64 0B
2026-11-19 14:02:31.425 [rs485-main] RSP modbus-rtu unit=1 read_holding bytes=8 regs=[42, 100, 7, 0] crc=ok
    raw 01 03 08 00 2A 00 64 00 07 00 00 ...
```

- The source name in brackets comes from `[[source]].name`.
- Direction labels are `REQ`/`RSP` for serial frames (inferred from the frame
  shape), `C>S`/`S>C` for proxy directions, `BUS` for a monitor stream where
  the side is unknown, and `SYS` for system messages.
- Warnings and errors are prefixed with `!`; colours highlight source,
  direction and protocol.
- The `raw` line appears when `hex = true` and the event has bytes. It is
  truncated to `hex_limit` bytes in the console and in text recordings; only
  JSONL keeps the full frame.

The tool prints a start line with its version, the number of selected sources
and the config path. Several sources run in parallel threads and every line
carries its source name.

## Recording

| Hotkey / flag | Action |
|---|---|
| `Ctrl+R` or `F2` | Start/stop a recording. |
| `F3` | Write a marker event to the console and to the active recording. |
| `Ctrl+C` | Stop the recording and exit with code 0. |
| `Ctrl+Q` | Same as Ctrl+C. |
| `--record` | Start a recording immediately. |
| `--record-jsonl` | Start immediately in JSONL; implies `--record` and overrides `[log] format`. |
| `--record-dir <dir>` | Override the recording folder; does not start a recording. |
| `--marker-file <file>` | Watch a file and turn every complete non-empty line into a marker. |
| `--no-hotkeys` | Do not capture Ctrl+R/F2/F3/Ctrl+C/Ctrl+Q. |

Hotkeys are captured only when stdin is a terminal and in raw mode. If stdin is
not a terminal, the sniffer logs `stdin is not a terminal; Ctrl+R disabled (use
--record)` and leaves the keys alone. The terminal is restored on Ctrl+C/Ctrl+Q
and on the normal exit path. With `--no-hotkeys`, a service manager controls
the process; recordings are flushed line by line, so an abrupt stop loses
nothing already written.

### Folder and file names

The folder comes from `[log] record_dir` (default `log`) or `--record-dir`.
Relative paths are resolved from the directory of the `prism-sniff` binary, so
the default is `log/` next to the tool. The folder is created on the first
recording.

Each session creates:

```text
sniff-YYYYMMDD-HHMMSS.log     # text
sniff-YYYYMMDD-HHMMSS.jsonl   # JSONL
```

The timestamp is local time. If a name already exists, a suffix `-1`, `-2`, …
is added.

### Text recordings

Text mode writes a header, then the same lines as the console without ANSI
colours, and a final stop line:

```text
# prism-sniff <version>
# started: 2026-11-19T14:02:31.400+01:00
# sources: rs485-main

2026-11-19 14:02:31.412 [rs485-main] REQ modbus-rtu unit=1 read_holding ...
...
# stopped: 2026-11-19T14:03:10.120+01:00
```

Every line is flushed immediately. Text recordings mirror the **visible**
console: frames hidden by `raw = false` are not included.

### JSONL recordings

JSONL is machine-readable. The first line is a meta record:

```json
{"meta":{"tool":"prism-sniff","version":"<version>","started":"2026-11-19T14:02:31.400+01:00","format":"jsonl","sources":["rs485-main"]}}
```

Then one event per line:

```json
{"t_ms":1234,"dir":"rx","bytes":"00 01 00 00 00 07 01 03 04 00 2A 00 64","note":"","source":"plc","protocol":"modbus-tcp","severity":"info","dir_label":"S>C","readings":[{"kind":"registers","unit":1,"area":"holding","start":10,"values":[42,100],"origin":"response"}]}
{"t_ms":1500,"dir":"tx","bytes":"...","note":"","source":"plc","protocol":"modbus-tcp","severity":"info","dir_label":"C>S","readings":[{"kind":"registers","unit":1,"area":"holding","start":10,"values":[7],"origin":"write"}]}
{"t_ms":1600,"dir":"note","bytes":"","note":"scenario=volume value=20","source":"marker","protocol":"marker","severity":"info","dir_label":"SYS","readings":[]}
```

- `t_ms` is milliseconds since the recording started.
- `dir` is `tx` (PC→device), `rx` (device→PC, also used for a passive `BUS`
  stream) or `note` (system/marker).
- `bytes` is the complete raw frame as uppercase hex, without `hex_limit`.
- `readings` is the structured value block extracted from the frame: a register
  or bit area, a start address, the values and the origin (`response` or
  `write`). It is empty for text, markers and frames without a known address.
- `note` carries the text of system and marker events; it is empty for normal
  frames.
- `source`, `protocol`, `severity` (`info`, `warn`, `error`) and `dir_label`
  keep the console context.
- JSONL captures every event, including frames hidden from the console by
  `raw = false`.
- Stopping a JSONL recording writes a final note event with
  `"note":"recording stopped"` and source `record`.

### Markers

Markers come from `F3` or from `--marker-file`. UI automation appends one line
per step, for example
`scenario=volume param=setpoint value=20 phase=before`, and each complete line
becomes a `note` event with `protocol = "marker"`.

- The marker file may not exist when the sniffer starts; it is polled every
  100 ms.
- Partial lines are buffered until the newline; blank lines are ignored.
- If the file is truncated or replaced, reading restarts from the beginning.
- Markers are printed to the console even when no recording is active, but only
  events that occur while a recording is active are written to the file.
- An `F3` marker uses source `hotkey`; a file marker uses source `marker`.

## Recipes

**Tap an RS-485 bus with a second adapter.** Use the `rs485-main` example above;
set `port` to the listen-only adapter. Leave `idle_ms` at `"auto"` so the gap
follows the baud rate and adapts to the chunk sizes the driver delivers.

**Decode a PLC connection without touching the PC configuration.** Put the TCP
proxy source in `sniff.toml`, point Prism at `127.0.0.1:1502` instead of the PLC
and leave the proxy's `target` at the real PLC endpoint. The sniffer logs both
directions while forwarding bytes unchanged.

**Observe Prism's own traffic without touching the port.** Enable `[mirror]` in
Prism, add a `kind = "prism"` source and start `prism-sniff`. Both processes can
run together: the sniffer subscribes read-only, and a slow or disconnected
sniffer only loses copies. Use the same `token` on both sides.

**See observed values as tags without a running Prism.** Enable `[control]` in
`sniff.toml`, then start `prism-dbg --sniff sniff.toml` (or plain `prism-dbg`
when the standard `devtools/sniffer/sniff.toml` exists). Configured addresses
use their real `device.tag` ids and engineering values; everything else appears
as `sniff_<source>.<unit>.<area>.<address>`. The debugger connects to the
sniffer only when Prism's `[debug]` endpoint is not reachable.

**Use a gateway monitor port.** Use `mode = "connect"` with the gateway's
monitor `address`. Set `protocol = "modbus-rtu"` (or `modbus-ascii`) when the
gateway forwards serial bytes, because the frame boundary is the idle gap.

**Record a reproducible test run.** Start with
`--record-jsonl --marker-file steps.txt`, let the UI automation append one line
per step, then analyse the `.jsonl` file. Every marker is a `note` event between
the frames that belong to that step.

**Validate before a long run.** `--check-config` reports syntax and semantic
errors without opening any port, and `--list` shows the effective source name,
kind, mode, protocol and endpoint after `--source` filtering.
