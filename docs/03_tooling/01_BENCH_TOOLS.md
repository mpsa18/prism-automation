# Bench tools: overview

Four helper programs ship in every project folder. They let you run, inspect and
test a project **without real equipment**: the simulator imitates field devices,
the debugger shows and changes values, the scanner discovers devices, and the
sniffer records bus traffic. All of them read the same `config/**` as the main
program, so there is nothing extra to keep in sync.

> **In the release pack** the project folder is `prism/`, next to `examples/` and
> `docs/`. All `devtools/...` paths below are relative to `prism/`.

| Binary | What it does | How it starts | Details |
|---|---|---|---|
| `prism-sim` | Simulated field: process image, physics, Modbus/OPC UA servers | **In a terminal: interactive panel.** Without a terminal (service, CI): serves headlessly. `check`, `run`, `tui` are optional. | [`02_SIMULATOR.md`](02_SIMULATOR.md) |
| `prism-dbg` | Debugger: live tags, writes, force/freeze, Modbus access | **No arguments: interactive panel** (a terminal is required), with defaults from `dbg.toml` next to the binary and endpoint discovery otherwise. Headless `control`, `watch`, `discover`, `tags`, `modbus` for scripts. | [`03_DEBUGGER.md`](03_DEBUGGER.md) |
| `prism-scan` | Read-only field discovery and config generation | **A `scan.toml` plan** (found automatically or passed with `--config`). No interactive mode. | [`04_SCANNER.md`](04_SCANNER.md) |
| `prism-sniff` | Passive bus sniffer, transparent relay and Prism mirror subscriber | **A `sniff.toml` config**; a line console with Ctrl+R/F2/F3 hotkeys. No full-screen UI. | [`05_SNIFFER.md`](05_SNIFFER.md) |

Every tool has its own `--help`. Only `prism-sim` and `prism-dbg` are
full-screen applications; `prism-scan` and `prism-sniff` print ordinary lines
and can run in a service or CI.

All four tools — and the core `prism` binary — keep their console window open
when started by double-clicking the `.exe` in Explorer. After a one-shot report
or an early error the window waits for Enter instead of closing, so the message
stays readable. A normal interactive exit (`q`, Ctrl+C, closing the panel) and
a normal core shutdown close the window immediately. In a shell, an IDE task or
a service the console is shared or absent, and no pause is inserted.

## What ships and where it lives

```text
<project>/
  prism(.exe)                         # the main program
  config/                             # devices, tags, northbound, scripts
  devtools/
    simulator/
      prism-sim(.exe)
      sim.toml                        # bench settings: physics, pacing, Control API
    debugger/
      prism-dbg(.exe)
      dbg.toml                        # optional: source endpoints, tokens, metrics, period
    scanner/
      prism-scan(.exe)
      scan.toml                       # discovery/generation plan
    sniffer/
      prism-sniff(.exe)
      sniff.toml                      # sources, protocols, recording
```

- The helpers arrive ready to run; there is nothing to build or install. On
  Linux and macOS the `.exe` suffix is omitted.
- Each tool owns its config: `prism init` writes the instance skeleton,
  `prism-sim init` writes `devtools/simulator/sim.toml`, `prism-scan --init`
  writes `scan.toml`, and `prism-sniff --init` writes `sniff.toml`. No command
  overwrites an existing file without `--force`. `dbg.toml` is optional and
  hand-written (the shipped instances include a commented file); explicit CLI
  flags override it.
- **Single source of truth: `config/**`.** The simulator and the debugger read
  the tag universe, register maps, declared types, initial values and device
  addresses from it. There is no generated copy to refresh. `dbg.toml` only
  selects the debugger's endpoints and panel defaults; it does not duplicate
  tags.
- **The tools find their instance themselves**: from an explicit flag
  (`--config`, `--sim`, `--root`), the current directory or its ancestors, or
  the executable location (`<root>/devtools/<tool>/prism-*`).
- `prism-dbg --device <name>` resolves the Modbus device folder
  `config/01_southbound/01_modbus/<name>` for its transport, `host:port` and
  unit id. `--modbus <host:port>` bypasses the config entirely.

## Quick start without hardware

Terminal 1 — simulated field. With a terminal it opens the panel; close the
panel or run it as a service to serve headlessly:

```bash
cd prism
devtools/simulator/prism-sim
```

Terminal 2 — validate and start the core:

```bash
cd prism
./prism --check-config
./prism
```

Terminal 3 — inspect live values:

```bash
cd prism
devtools/debugger/prism-dbg
```

Useful non-interactive checks:

```bash
devtools/simulator/prism-sim check      # validate the simulated field, no ports
devtools/debugger/prism-dbg tags        # print the config tag universe
devtools/scanner/prism-scan --dry-run   # validate a scan plan without connecting
```

## Exit codes

| Tool | `0` | `1` | `2` |
|---|---|---|---|
| `prism-sim` | success / valid config | `check` found errors | usage or internal error |
| `prism-dbg` | success | command failed (API or Modbus exception) | usage or transport error |
| `prism-scan` | success (also: nothing found) | report/generation error | usage or plan/config error |
| `prism-sniff` | normal exit (also: some sources failed) | every selected source failed | usage or config error |

## Which tool for which job

| Task | Tool |
|---|---|
| Run a project with no hardware | `prism-sim` |
| See why a device is offline, force a test value, read raw Modbus | `prism-dbg` |
| Find devices, unit ids and register maps before writing config | `prism-scan` |
| Import a tag map from STEP 7, TIA Portal, a gateway or a CSV/JSON export | `prism-scan` (`[[import]]`, `--export-map`) |
| Watch or record traffic on a live bus | `prism-sniff` |
| See observed bus values as tags without a running Prism | `prism-sniff` `[control]` + `prism-dbg --sniff` |
| Create the project skeleton | `prism init` |

## If something does not work

| Symptom | What to check |
|---|---|
| `cannot bind <ip:port> for device …` | The machine does not own the device address: assign it, or override the endpoint for a single-device stand with `[modbus] listen` in the bench file. |
| The core shows a device OFFLINE | The simulator is not running, serves a different address, or uses a different unit id. |
| `control api … offline` while Prism runs | Enable `[debug]` in `config/00_core/00_app.toml`; the debugger then uses `127.0.0.1:7200` instead of the simulator. |
| `pause` / `resume` / `shutdown` answer `unsupported` | These are simulator-only. The core debug API serves reload commands; `force`/`freeze`/`release` work against both. |
| `prism-sniff` cannot open a COM port | Windows COM ports are exclusive-use; use a listen-only adapter, a gateway monitor port, or an inline virtual pair. |
| `scan.toml` / `sniff.toml` not found | Run the tool's `--init` (or pass `--config`); configs are never created silently. |
| `prism-scan` reports one PLC on several unit ids | The Modbus TCP server ignores the unit id. `[scan] dedupe_units` (default `true`) keeps the lowest; narrow `units = "1"` or set `dedupe_units = false` only for a real gateway. |
| `prism-scan` generates registers that are not in the PLC | Modbus has no map discovery and many servers answer unmapped reads with zeros. Scan the known range from the PLC program and use an explicit `data_type`; low-confidence `auto` tags are listed as comments, not written. Or import the project map with `[[import]]`. |
| `prism-scan` skips imported S7 DB rows | The DB is optimized or the export has a symbolic address. Export a non-optimized DB with absolute offsets, use TIA Openness, or use an OPC UA server. |
| Reload stays `pending` | The change is staged: confirm with `prism-dbg control reload_confirm` or `y` in the panel. |

## Tool pages

- [`02_SIMULATOR.md`](02_SIMULATOR.md) — simulated field, tag behaviours, dtasm,
  several simulators, profile folders, duplicate-tag protection;
- [`03_DEBUGGER.md`](03_DEBUGGER.md) — CLI, endpoint discovery, control/watch/tags/
  Modbus, override lifetime, every panel screen and key;
- [`04_SCANNER.md`](04_SCANNER.md) — scan plans, discovery, register rules, type
  inference, generated config;
- [`05_SNIFFER.md`](05_SNIFFER.md) — serial taps, TCP proxy/connect, protocol
  decoding, recording and markers.

Related material:

- Device tags and `[tag.fail]`: [`02_communication/01_DEVICES.md`](../02_communication/01_DEVICES.md)
- Rhai scripting and its validation: [`04_logic/01_RHAI.md`](../04_logic/01_RHAI.md)
- Alarm rules: [`04_logic/02_ALARMS.md`](../04_logic/02_ALARMS.md)
- Deployment and licensing: [`06_operations/01_LICENSING.md`](../06_operations/01_LICENSING.md)
