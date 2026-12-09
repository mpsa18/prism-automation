	# Linux Production Deployment Guide

## Overview
This operational manual provides step-by-step instructions for deploying and supervising the pre-compiled **Prism Industrial Gateway** on enterprise Linux systems (Debian, Ubuntu, RHEL, Rocky Linux, Alpine).

The binary follows a **zero-install model**: a single self-contained executable with no external runtime dependencies, no wrapper scripts, and no installer. All optional OS integration (service registration) is built into the binary itself.

---

## 1. Distribution Layout & Installation

Extract the distribution archive, then copy the platform instance from `prism/`
into the standard enterprise software directory `/opt/prism`:

```bash
# 1. Unpack the release next to the target directory
unzip prism-<version>-linux.zip -d /tmp/prism-release

# 2. Verify the bundle before installing
(cd /tmp/prism-release && sha256sum -c SHA256SUMS)

# 3. Create the installation directory and copy the platform instance
sudo mkdir -p /opt/prism
sudo cp -a /tmp/prism-release/prism/. /opt/prism/

# 4. Keep the ready example (optional but recommended)
sudo cp -a /tmp/prism-release/examples /opt/prism/
sudo cp /tmp/prism-release/README-*.md /tmp/prism-release/LICENSE \
    /tmp/prism-release/THIRD_PARTY_NOTICES.md /opt/prism/

# 5. User guides are a separate download (optional)
unzip prism-<version>-docs.zip -d /tmp/prism-docs
sudo cp -a /tmp/prism-docs/docs /opt/prism/

# 6. Verify directory contents
ls /opt/prism
```

Expected directory tree:
```text
/opt/prism/
├── prism                           # Self-contained executable (statically linked)
├── config/                         # Production TOML configuration directory
├── scripts/                        # Operational Rhai scripts
├── devtools/                       # simulator, debugger, scanner, sniffer, tooling
├── data/                           # Logs, alarms, and persistent runtime state
├── udev/
│   └── 99-industrial-serial.rules  # Optional RS-485 persistence rules
├── docs/                           # User guides (optional, from the docs archive)
├── examples/tour/                  # Complete project, runs without hardware
├── README-RU.md                    # Quick start (Russian)
├── README-EN.md                    # Quick start (English)
├── LICENSE                         # Prism Community edition license
└── THIRD_PARTY_NOTICES.md          # Third-party license texts
```

> **Note:** No `run.sh`, service manifests, or helper scripts are packaged — they are not required. The binary discovers `config/`, `scripts/`, and `data/` automatically relative to its own location.

---

## 2. Hardware Access Permissions

If the gateway runs in the foreground under a regular user (not as a system service), grant serial port access:

```bash
# Add runtime user to the serial group (dialout on Debian/Ubuntu, uucp on RHEL)
sudo usermod -aG dialout $USER
newgrp dialout
```

> When running via the built-in service commands (Section 4), the process runs as root by default; adjust the generated unit file `/etc/systemd/system/prism.service` if a restricted service account is required by your security policy.

---

## 3. Privileged Port Binding

If the gateway hosts server protocols on privileged ports (< 1024), such as standard Modbus TCP (port 502), grant the capability once:

```bash
sudo setcap 'cap_net_bind_service=+ep' /opt/prism/prism
```

> The capability flag survives reboots but is reset if the binary is replaced — re-apply after upgrades.

---

## 4. Service Lifecycle via Built-in Commands

All service management is performed by the executable itself. Commands require `sudo` (they write to `/etc/systemd/system/`).

```bash
cd /opt/prism

# 1. Validate configuration before going live
./prism --check-config

# 2. Register the gateway as an auto-starting systemd service
sudo ./prism service install

# 3. Start the service
sudo ./prism service start

# 4. Check operational status
sudo ./prism service status

# 5. Stop the service (graceful: systemd sends SIGTERM,
#    which triggers the built-in shutdown flush)
sudo ./prism service stop

# 6. Full removal — stops, disables, and deletes the unit file
sudo ./prism service uninstall
```

What `service install` does internally:
1. Generates `/etc/systemd/system/prism.service` with absolute paths to the current binary (`Restart=always`, `RestartSec=5`).
2. Runs `systemctl daemon-reload` and `systemctl enable prism.service`.

Because the gateway natively handles SIGTERM (graceful shutdown of device polling and `on_close` scripts), `systemctl restart` / `service stop` perform a clean stop without data loss.

---

## 5. Deterministic Serial Ports (Modbus RTU / RS-485 via udev)

USB-to-RS485 adapters may swap device node indices (`/dev/ttyUSB0` vs `/dev/ttyUSB1`) across reboots. Install the bundled rules to pin persistent symbolic links:

```bash
# 1. Inspect converter attributes (replace with your vendor/product IDs)
udevadm info -a -n /dev/ttyUSB0 | grep -E 'idVendor|idProduct'

# 2. Install and edit the rules accordingly
sudo cp /opt/prism/udev/99-industrial-serial.rules /etc/udev/rules.d/
sudo nano /etc/udev/rules.d/99-industrial-serial.rules

# 3. Reload udev subsystem
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Then reference the persistent link (e.g., `/dev/tty_modbus_field`) in `config/01_southbound/01_modbus/devices.toml`.

An alternative that needs no udev rules and also works on Windows (where COM
numbers change after replug) is the USB descriptor matcher
`[device.serial.match]` (`usb_serial` / `vid` / `pid` / `product`), see
`02_communication/01_DEVICES.md`. The port is re-resolved on every connect:

```bash
# Which adapters are present and how the configured devices resolve to them
./prism serial list --config-dir /opt/prism/config
```

---

## 6. Firewall Configuration

Permit traffic strictly on ports defined by your active pipeline:

```bash
# UFW (Debian/Ubuntu)
sudo ufw allow 1883/tcp comment "MQTT broker"
sudo ufw allow 4840/tcp comment "OPC UA server"
sudo ufw allow 502/tcp  comment "Modbus TCP server"
sudo ufw reload

# FirewallD (RHEL/Rocky)
sudo firewall-cmd --permanent --add-port={1883,4840,502}/tcp
sudo firewall-cmd --reload
```

---

## 7. Updates and Rollback

Use the packaged `deploy/linux/prism-update.sh` helper (POSIX `bash`) instead of
replacing `prism` by hand. It keeps `config/`, `data/` and `licensing/` in
place, validates the existing tree with the **new** binary before stopping the
service, and restores the previous binary/config automatically if the service
does not start.

```bash
# 1. Verify the artifact against the published checksum
sha256sum /tmp/prism-<new-version>

# 2. Update (service stops and starts automatically)
sudo /opt/prism/deploy/linux/prism-update.sh \
    --instance /opt/prism \
    --binary /tmp/prism-<new-version> \
    --sha256 <hash-from-SHA256SUMS>

# 3. Dry run: checks the artifact and prints the planned backup, changes nothing
sudo /opt/prism/deploy/linux/prism-update.sh \
    --instance /opt/prism --binary /tmp/prism-<new-version> --dry-run

# 4. Roll back to a backup made by the script
sudo /opt/prism/deploy/linux/prism-update.sh \
    --instance /opt/prism \
    --rollback /opt/prism/backup/update-YYYYMMDD-HHMMSS
```

What the update does:

1. checks the new binary's SHA-256 (when `--sha256` is given);
2. backs up the binary, `config/`, `licensing/` and `.build.json` to
   `/opt/prism/backup/update-YYYYMMDD-HHMMSS/`;
3. runs `prism.new --check-config` **before any downtime**; a rejected
   configuration aborts the update and leaves the running instance untouched;
4. stops the service, keeps the old binary as `/opt/prism/prism.prev`, installs
   the new one and starts the service;
5. rolls back automatically if the service fails to start;
6. polls `http://127.0.0.1:9090/health` for 10 s and prints a warning if the
   endpoint does not answer (the update is not reverted on a health timeout —
   check the log and the endpoint manually).

Override the unit name or the health URL with `PRISM_SERVICE` and
`PRISM_HEALTH_URL`. Add `--no-service` to swap the binary without calling
`systemctl` (bench/CI); start the core yourself afterwards.

> If the core binds privileged ports, re-apply
> `sudo setcap 'cap_net_bind_service=+ep' /opt/prism/prism` after the update
> (see Section 3).
>
> There is no automatic configuration schema migration yet: the pre-flight
> `--check-config` rejects a tree the new binary cannot load, and the rollback
> restores the configuration backup together with the binary. Read the release
> upgrade notes before updating.

On Windows, stop the service (`prism service stop`), replace `prism.exe` with
the new signed binary keeping `config/`, `data/` and `licensing/`, run
`prism --check-config` and start the service again.

For a diagnostic bundle after an update, run
`./prism --support-bundle /tmp/prism-support` (Section 8).

---

## 8. Troubleshooting

| Symptom | Diagnosis |
| :--- | :--- |
| `service install` fails with permission error | Run with `sudo`; deployment user must be root |
| Service starts, then restarts continuously | Run `./prism --check-config`; inspect logs with `journalctl -u prism -n 100` |
| Serial port permission denied (foreground mode) | User is not in `dialout`/`uucp` group (Section 2) |
| Ports below 1024 refuse to bind | Apply `setcap` (Section 3) |
| Device stays offline although the port/socket opened | `Online` is published after the first successful read, not after `connect()`. Check the log for `waiting for the first read`, the first read error and reconnect attempts |
| Update aborted before stopping the service | The new binary rejected the configuration; see `/opt/prism/backup/update-*/check-config-new.txt`. The running instance was not touched |
| Need to send diagnostics to support | Run `./prism --support-bundle /tmp/prism-support` (read-only, works while running); secrets are redacted, the license key is not included. Review logs before sending outside the organisation |
