# Prism tour — a small project that shows every part of Prism

Unzip the release, open a terminal in this folder and run:

```sh
# Linux / macOS
./devtools/simulator/prism-sim        # keep this window open
./prism --check-config
./prism
./devtools/debugger/prism-dbg         # in a third terminal
```

```bat
:: Windows
devtools\simulator\prism-sim.exe
prism.exe --check-config
prism.exe
devtools\debugger\prism-dbg.exe
```

The example covers:

| Folder | What it demonstrates |
|---|---|
| `config/00_core/` | program identity, logging, debug API, license paths |
| `config/01_southbound/01_modbus/` | one Modbus TCP device with five tags (registers, scaling, read/write) |
| `config/01_southbound/04_virtual_tags/` | a calculated tag (Rhai expression), a scratch-pad tag and ADRC diagnostics |
| `config/01_southbound/05_alarms/` | an alarm rule with a limit and hysteresis |
| `config/01_southbound/06_history/` | an in-memory history buffer for two tags |
| `config/02_northbound/01_mqtt/` | broker settings, channel contracts and JSON payload templates |
| `config/02_northbound/02_opc_server/` | Prism as an OPC UA server with three exported tags |
| `config/03_wasm/` | a working `prism-adrc` heater loop plus commented compute, ML and report examples |
| `scripts/` | lifecycle hooks and a background poll loop in Rhai |
| `devtools/simulator/sim.toml` | the simulated PLC that replaces the real device |

Every file starts with a header explaining what it does and which values are
safe to change. The ports are loopback-only, so the tour runs without a network.

What to try:

1. In `prism-dbg`, watch `tour_plc.temperature`. The `prism-adrc` heater loop
   drives the heater coil (`tour_plc.heater`) with software PWM to hold
   `tour_plc.setpoint`; `calculations.heater_duty` shows the duty and
   `calculations.heater_mode` the ADRC stage.
2. Set the target (the bench starts at ambient 20 °C):
   `control set tour_plc.setpoint 60`. The ADRC setpoint profile ramps the
   temperature smoothly and holds it in a few minutes.
3. Raise the setpoint above 80 °C (for example to 85) and watch
   `alarm.temperature_high` appear.
4. Point an MQTT client at `localhost:1883` and watch `prism/telemetry`.
5. Connect an OPC UA client to `opc.tcp://127.0.0.1:4840` and read
   `ns=2;s=tour_plc.temperature`.

## ADRC heater loop

`config/03_wasm/02_compute/control/` connects the tour to `prism-adrc`:

- `00_plugin.toml` declares the signed plugin artifact from
  `plugins/prism-adrc/`;
- `10_heat.toml` is one control loop: PV `tour_plc.temperature`, SP
  `tour_plc.setpoint`, PWM output `tour_plc.heater`.

The simulator models the heater as a **dtasm** digital twin (Siemens Digital
Twin Assembly) in `digital-twin/thermal/`: first order with ambient losses,
70 °C rise at full power, tau 90 s, ambient 20 °C. Holding 60 °C takes about
57 % duty.
`diag_log = true` prints one ADRC state line every 5 ticks into
`logs/prism.log` (visible in `prism-dbg` -> Logs); set it to `false` after
tuning.

The twin source is a standalone crate. Build it into core wasm (the system
`wasm32` std is built from `rust-src`) and copy the artifact next to the bench:

```sh
cd examples/tour/digital-twin/thermal
RUSTC_BOOTSTRAP=1 cargo build -Z build-std=std,panic_abort \
  --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/tour_thermal_twin.wasm \
  ../../plugins/digital_twin/
```

**Licensing.** A plugin license is a separate file, independent of the core
license:

```text
licensing/wasm_licenses/prism-adrc.license.key
```

Without it, `prism-adrc` runs **one** compute block per instance (free tier).
This tour has exactly one block, so it works without a license. Adding a second
`[[block]]` would be skipped by the host; a paid license adds `max_blocks` (or
unlimited when the field is omitted). A paid license is issued by the vendor for
the instance and HWID; see `docs/ACTIVATION_GUIDE.md`.

Rebuild the plugin after changing `crates/compute-plugin-adrc`:

```sh
cargo build --manifest-path crates/compute-plugin-adrc/Cargo.toml \
  --target wasm32-wasip2 --release --target-dir target
cp target/wasm32-wasip2/release/compute_plugin_adrc.wasm \
  examples/tour/plugins/prism-adrc/
```
