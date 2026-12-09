#!/usr/bin/env bash
# Prism update / rollback helper for a Linux instance.
#
# Update:
#   deploy/linux/prism-update.sh --instance /opt/prism --binary /tmp/prism-new \
#       [--sha256 <sha256-of-new-binary>]
#
# Rollback to a backup made by this script:
#   deploy/linux/prism-update.sh --instance /opt/prism \
#       --rollback /opt/prism/backup/update-YYYYMMDD-HHMMSS
#
# Options:
#   --no-service   do not call systemctl (bench / CI); the caller starts the core
#   --dry-run      verify the new binary and the configuration, do not swap
#   PRISM_SERVICE  systemd unit name (default: prism)
#   PRISM_HEALTH_URL  liveness URL (default: http://127.0.0.1:9090/health)
set -euo pipefail

SERVICE_NAME="${PRISM_SERVICE:-prism}"
HEALTH_URL="${PRISM_HEALTH_URL:-http://127.0.0.1:9090/health}"

usage() {
  cat <<'USAGE'
Usage:
  prism-update.sh --instance <dir> --binary <new-prism> [--sha256 <hash>]
                  [--no-service] [--dry-run]
  prism-update.sh --instance <dir> --rollback <backup-dir> [--no-service]

The update keeps config/, data/ and licensing/ in place, backs up the binary,
config, licensing and .build.json, validates the existing config with the new
binary (`--check-config`) before stopping the service, and rolls back
automatically if the service does not start. A failed update leaves the running
instance untouched.
USAGE
}

die() {
  echo "error: $*" >&2
  exit 1
}

instance=""
new_bin=""
expected_sha=""
rollback_dir=""
no_service=0
dry_run=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --instance) instance="${2:-}"; shift 2 ;;
    --binary) new_bin="${2:-}"; shift 2 ;;
    --sha256) expected_sha="${2:-}"; shift 2 ;;
    --rollback) rollback_dir="${2:-}"; shift 2 ;;
    --no-service) no_service=1; shift ;;
    --dry-run) dry_run=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1 (see --help)" ;;
  esac
done

[ -n "$instance" ] || die "--instance is required"
[ -d "$instance" ] || die "instance directory not found: $instance"
[ -d "$instance/config" ] || die "not an instance (config/ missing): $instance"
instance="$(cd "$instance" && pwd)"
binary="$instance/prism"
backup_root="$instance/backup"

service_active() {
  command -v systemctl >/dev/null 2>&1 && systemctl is-active --quiet "$SERVICE_NAME"
}

stop_service() {
  if [ "$no_service" -eq 0 ] && service_active; then
    systemctl stop "$SERVICE_NAME"
    service_was_active=1
  fi
}

start_service() {
  if [ "$no_service" -eq 0 ]; then
    systemctl start "$SERVICE_NAME"
  fi
}

wait_healthy() {
  [ "$no_service" -eq 0 ] || return 0
  command -v curl >/dev/null 2>&1 || return 0
  local attempt=0
  while [ "$attempt" -lt 10 ]; do
    if curl -fsS --max-time 1 "$HEALTH_URL" >/dev/null 2>&1; then
      return 0
    fi
    attempt=$((attempt + 1))
    sleep 1
  done
  return 1
}

restore_from_backup() {
  local source="$1"
  if [ -f "$source/prism" ]; then
    cp -a "$source/prism" "$instance/prism"
  fi
  if [ -d "$source/config" ]; then
    rm -rf "$instance/config"
    cp -a "$source/config" "$instance/config"
  fi
  if [ -d "$source/licensing" ]; then
    rm -rf "$instance/licensing"
    cp -a "$source/licensing" "$instance/licensing"
  fi
  if [ -f "$source/.build.json" ]; then
    cp -a "$source/.build.json" "$instance/.build.json"
  fi
}

if [ -n "$rollback_dir" ]; then
  [ -d "$rollback_dir" ] || die "rollback directory not found: $rollback_dir"
  [ -f "$rollback_dir/prism" ] || die "rollback directory has no prism binary: $rollback_dir"
  service_was_active=0
  stop_service
  restore_from_backup "$rollback_dir"
  start_service
  if ! wait_healthy; then
    echo "warning: rollback done, but $HEALTH_URL did not answer within 10 s" >&2
  fi
  echo "rollback complete: $instance (from $rollback_dir)"
  exit 0
fi

[ -n "$new_bin" ] || die "--binary is required (or use --rollback)"
[ -f "$new_bin" ] || die "new binary not found: $new_bin"
[ -f "$binary" ] || die "current binary not found: $binary"

if [ -n "$expected_sha" ]; then
  command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required for --sha256"
  actual_sha="$(sha256sum "$new_bin" | awk '{print $1}')"
  [ "$actual_sha" = "$expected_sha" ] || die "sha256 mismatch: expected $expected_sha, got $actual_sha"
fi

stamp="$(date +%Y%m%d-%H%M%S)"
backup="$backup_root/update-$stamp"

if [ "$dry_run" -eq 1 ]; then
  echo "dry run: binary $new_bin"
  echo "dry run: instance $instance"
  echo "dry run: would back up to $backup and validate with --check-config"
  exit 0
fi

mkdir -p "$backup"
cp -a "$binary" "$backup/prism"
cp -a "$instance/config" "$backup/config"
[ -d "$instance/licensing" ] && cp -a "$instance/licensing" "$backup/licensing" || true
[ -f "$instance/.build.json" ] && cp -a "$instance/.build.json" "$backup/.build.json" || true

cp -a "$new_bin" "$instance/prism.new"
chmod +x "$instance/prism.new"

# Validate the existing configuration with the new binary before any downtime.
if ! (cd "$instance" && ./prism.new --check-config >"$backup/check-config-new.txt" 2>&1); then
  rm -f "$instance/prism.new"
  echo "new binary rejected the existing configuration; see $backup/check-config-new.txt" >&2
  echo "the running instance was not touched" >&2
  exit 1
fi

service_was_active=0
stop_service

if [ -f "$instance/prism.prev" ]; then
  rm -f "$instance/prism.prev"
fi
mv "$binary" "$instance/prism.prev"
mv "$instance/prism.new" "$instance/prism"

if ! start_service; then
  echo "service did not start; restoring the previous binary and config" >&2
  restore_from_backup "$backup"
  start_service || true
  exit 1
fi

if [ "$no_service" -eq 0 ] && ! systemctl is-active --quiet "$SERVICE_NAME"; then
  echo "service did not start; restoring the previous binary and config" >&2
  restore_from_backup "$backup"
  start_service || true
  exit 1
fi

if ! wait_healthy; then
  echo "warning: update done, but $HEALTH_URL did not answer within 10 s" >&2
  echo "check the log and the health endpoint; backup: $backup" >&2
fi

echo "update complete"
echo "  instance : $instance"
echo "  backup   : $backup"
echo "  previous : $instance/prism.prev"
echo "  rollback : deploy/linux/prism-update.sh --instance $instance --rollback $backup"
