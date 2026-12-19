#!/usr/bin/env bash
# Build and deploy an update to an existing installation.
#
# Runs locally: builds the release binary, regenerates image variants, syncs
# static media, uploads the binary, then runs the server-side backup/install/
# migrate/render/restart steps over SSH.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

usage() {
  cat <<'EOF'
Usage: scripts/update-site.sh [options] [ssh-target]

Builds and deploys an update to an existing installation over SSH.
Deployment values must be supplied via environment variables; no site-specific
defaults are stored in this script.

Options:
  -n, --dry-run         Print local commands without executing them
      --skip-build      Reuse the existing release binary
      --skip-images     Do not run scripts/optimize-images.sh
      --skip-static     Do not rsync static/ to the server
      --skip-db-backup  Skip pg_dump before installing the update
  -h, --help            Show this help

Required environment variables:
  DEPLOY_HOST          SSH target (alternative to positional ssh-target)
  REMOTE_STATIC_DIR    Remote static media directory
  REMOTE_BIN_PATH      Remote installed binary path
  REMOTE_CONFIG        Remote config path
  REMOTE_ENV_FILE      Remote environment file path
  SERVICE_NAME         systemd service name
  SERVICE_USER         User for migrate/render-content (may be empty)
  DB_NAME              PostgreSQL database name (unless --skip-db-backup)
  DB_USER              PostgreSQL user (unless --skip-db-backup)
  DB_HOST              PostgreSQL host (unless --skip-db-backup)

Optional environment variables:
  SUDO                 Privilege command (default: sudo; set empty for root)
  REMOTE_BACKUP_DIR    Server directory for DB backups (default: remote $HOME)
  REMOTE_TMP_BIN       Temporary upload path (default: /tmp/<binary>.new)
  REMOTE_STATIC_STAGE  Server staging dir for static uploads
                       (default: /tmp/<binary>.static)
  REMOTE_STATIC_OWNER  Owner:group for staged static media on the server
                       (default: keep rsync's ownership)
  HEALTH_CHECK_HOST    Host header for the local health check (default: none)
EOF
}

DRY_RUN=0
SKIP_BUILD=0
SKIP_IMAGES=0
SKIP_STATIC=0
SKIP_DB_BACKUP=0
HOST=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    -n|--dry-run)
      DRY_RUN=1
      shift
      ;;
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    --skip-images)
      SKIP_IMAGES=1
      shift
      ;;
    --skip-static)
      SKIP_STATIC=1
      shift
      ;;
    --skip-db-backup)
      SKIP_DB_BACKUP=1
      shift
      ;;
    --host)
      if [[ $# -lt 2 ]]; then
        echo "error: --host requires a value" >&2
        exit 1
      fi
      HOST="$2"
      shift 2
      ;;
    -*)
      echo "error: unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
    *)
      if [[ -n "$HOST" ]]; then
        echo "error: unexpected argument: $1" >&2
        usage >&2
        exit 1
      fi
      HOST="$1"
      shift
      ;;
  esac
done

HOST="${HOST:-${DEPLOY_HOST:-}}"

MISSING=()
require_var() {
  local name="$1"
  if [[ -z "${!name:-}" ]]; then
    MISSING+=("$name")
  fi
}

require_set_var() {
  local name="$1"
  if [[ ! -v "$name" ]]; then
    MISSING+=("$name")
  fi
}

if [[ -z "$HOST" ]]; then
  MISSING+=("DEPLOY_HOST")
fi
require_var REMOTE_BIN_PATH
require_var REMOTE_CONFIG
require_var REMOTE_ENV_FILE
require_var SERVICE_NAME
require_set_var SERVICE_USER
if [[ "$SKIP_STATIC" == 0 ]]; then
  require_var REMOTE_STATIC_DIR
fi
if [[ "$SKIP_DB_BACKUP" == 0 ]]; then
  require_var DB_NAME
  require_var DB_USER
  require_var DB_HOST
fi

if [[ ${#MISSING[@]} -gt 0 ]]; then
  echo "error: missing required deployment configuration:" >&2
  printf '  %s\n' "${MISSING[@]}" >&2
  echo "Export the required variables in your shell (or terminal manager) and retry; see --help." >&2
  exit 1
fi

REMOTE_BIN_PREV="${REMOTE_BIN_PATH}.prev"
SUDO="${SUDO-sudo}"
REMOTE_BACKUP_DIR="${REMOTE_BACKUP_DIR:-}"
REMOTE_TMP_BIN="${REMOTE_TMP_BIN:-/tmp/$(basename "$REMOTE_BIN_PATH").new}"
REMOTE_STATIC_STAGE="${REMOTE_STATIC_STAGE:-/tmp/$(basename "$REMOTE_BIN_PATH").static}"
REMOTE_STATIC_OWNER="${REMOTE_STATIC_OWNER:-}"

run() {
  if [[ "$DRY_RUN" == 1 ]]; then
    printf '+'
    printf ' %q' "$@"
    printf '\n'
  else
    "$@"
  fi
}

need_command() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "error: required command not found: $1" >&2
    exit 1
  fi
}

if [[ -n "$(git status --porcelain)" ]]; then
  echo "warning: working tree has uncommitted changes; deploying the current tree" >&2
fi

if [[ "$DRY_RUN" == 0 ]]; then
  need_command ssh
  need_command scp
  need_command rsync
fi

if [[ "$SKIP_BUILD" == 0 ]]; then
  echo "==> Building release binary"
  run "$ROOT/scripts/build-release.sh"
elif [[ ! -x "$ROOT/dist/meirkrihelicom" ]]; then
  echo "error: --skip-build requested but dist/meirkrihelicom is missing" >&2
  exit 1
fi

if [[ "$SKIP_IMAGES" == 0 ]]; then
  if command -v magick >/dev/null 2>&1; then
    echo "==> Generating responsive image variants"
    run "$ROOT/scripts/optimize-images.sh"
  else
    echo "warning: ImageMagick 7 (magick) not found; skipping image variant generation" >&2
  fi
fi

if [[ "$SKIP_STATIC" == 0 ]]; then
  echo "==> Uploading static media to staging directory"
  stage_path_q="$(printf '%q' "$REMOTE_STATIC_STAGE")"
  run ssh "$HOST" "rm -rf -- $stage_path_q && mkdir -p -- $stage_path_q"
  run rsync -az --no-owner --no-group "$ROOT/static/" "$HOST:$REMOTE_STATIC_STAGE/"
fi

echo "==> Uploading binary"
run scp -q "$ROOT/dist/meirkrihelicom" "$HOST:$REMOTE_TMP_BIN"

remote_values=(
  "$REMOTE_TMP_BIN"
  "$REMOTE_BIN_PATH"
  "$REMOTE_BIN_PREV"
  "$REMOTE_CONFIG"
  "$REMOTE_ENV_FILE"
  "$SERVICE_NAME"
  "$SERVICE_USER"
  "${DB_NAME:-}"
  "${DB_USER:-}"
  "${DB_HOST:-}"
  "$REMOTE_BACKUP_DIR"
  "$SUDO"
  "$SKIP_DB_BACKUP"
  "$(if [[ "$SKIP_STATIC" == 0 ]]; then printf '%s' "$REMOTE_STATIC_STAGE"; fi)"
  "${REMOTE_STATIC_DIR:-}"
  "$REMOTE_STATIC_OWNER"
  "${HEALTH_CHECK_HOST:-}"
)
remote_args=""
for value in "${remote_values[@]}"; do
  printf -v quoted '%q' "$value"
  remote_args+=" $quoted"
done

if [[ "$DRY_RUN" == 1 ]]; then
  echo "+ ssh -t $HOST bash -s --$remote_args  # backup, install, migrate, render-content, restart"
  exit 0
fi

remote_script="$(cat <<'REMOTE_SCRIPT'
set -euo pipefail

tmp_bin="$1"
bin="$2"
prev_bin="$3"
config="$4"
env_file="$5"
service="$6"
service_user="$7"
db_name="$8"
db_user="$9"
db_host="${10}"
backup_dir="${11}"
sudo_cmd="${12}"
skip_db_backup="${13}"
static_stage="${14}"
static_dir="${15}"
static_owner="${16}"
health_host="${17}"

run_root() {
  if [[ -n "$sudo_cmd" ]]; then
    $sudo_cmd "$@"
  else
    "$@"
  fi
}

run_cli() {
  local subcommand="$1"
  local snippet='
    set -euo pipefail
    env_file="$1"
    bin="$2"
    config="$3"
    subcommand="$4"
    if [[ -r "$env_file" ]]; then
      set -a
      # shellcheck disable=SC1090
      . "$env_file"
      set +a
    fi
    exec "$bin" --config "$config" "$subcommand"
  '
  if [[ -n "$sudo_cmd" && -n "$service_user" ]]; then
    $sudo_cmd -u "$service_user" bash -c "$snippet" _ \
      "$env_file" "$bin" "$config" "$subcommand"
  elif [[ -n "$sudo_cmd" ]]; then
    $sudo_cmd bash -c "$snippet" _ \
      "$env_file" "$bin" "$config" "$subcommand"
  else
    bash -c "$snippet" _ "$env_file" "$bin" "$config" "$subcommand"
  fi
}

if [[ "$skip_db_backup" == 1 ]]; then
  echo "Skipping database backup"
else
  backup_dir="${backup_dir:-$HOME}"
  mkdir -p "$backup_dir"
  backup_file="$backup_dir/${service}-backup-$(date +%Y%m%d-%H%M%S).sql"
  echo "Backing up database $db_name to $backup_file"
  if [[ -r "$env_file" ]]; then
    set -a
    # shellcheck disable=SC1090
    . "$env_file"
    set +a
  elif [[ -n "$sudo_cmd" ]]; then
    LAHAK_DATABASE__PASSWORD="$($sudo_cmd bash -c '
      set -euo pipefail
      set -a
      # shellcheck disable=SC1090
      . "$1"
      set +a
      printf "%s" "${LAHAK_DATABASE__PASSWORD:-}"
    ' _ "$env_file")"
  fi
  if [[ -n "${LAHAK_DATABASE__PASSWORD:-}" ]]; then
    export PGPASSWORD="$LAHAK_DATABASE__PASSWORD"
  fi
  pg_dump -h "$db_host" -U "$db_user" -d "$db_name" \
    --no-owner --no-privileges -f "$backup_file"
fi

echo "Backing up current binary"
if run_root test -x "$bin"; then
  run_root cp -p "$bin" "$prev_bin"
fi

echo "Installing new binary"
run_root install -m 0755 "$tmp_bin" "${bin}.new"
run_root mv -f "${bin}.new" "$bin"
rm -f "$tmp_bin"

if [[ -n "$static_stage" ]]; then
  echo "Installing static media into $static_dir"
  # Normalize permissions so the web server can read/traverse static files
  # regardless of the upload user's umask or directory modes.
  rsync_args=(-a --chmod=D755,F644)
  if [[ -n "$static_owner" ]]; then
    rsync_args+=(--chown="$static_owner")
  fi
  run_root rsync "${rsync_args[@]}" "$static_stage/" "$static_dir/"
  rm -rf -- "$static_stage"
fi

echo "Stopping $service"
run_root systemctl stop "$service"

echo "Applying migrations"
if ! run_cli migrate; then
  echo "error: migrate failed; $service is stopped and $prev_bin is the previous binary" >&2
  exit 1
fi

echo "Re-rendering cached content"
if ! run_cli render-content; then
  echo "error: render-content failed; $service is stopped and $prev_bin is the previous binary" >&2
  exit 1
fi

echo "Starting $service"
if ! run_root systemctl start "$service"; then
  echo "error: failed to start $service; check journalctl -u $service" >&2
  exit 1
fi

if command -v curl >/dev/null 2>&1; then
  curl_args=(-fsS --max-time 5)
  if [[ -n "$health_host" ]]; then
    curl_args+=(-H "Host: $health_host")
  fi
  healthy=0
  for _ in {1..15}; do
    if curl "${curl_args[@]}" http://127.0.0.1:8000/health-check >/dev/null; then
      healthy=1
      break
    fi
    sleep 1
  done
  if [[ "$healthy" == 1 ]]; then
    echo "Health check passed"
  else
    echo "warning: health check failed; check journalctl -u $service" >&2
    run_root journalctl -u "$service" -n 20 --no-pager || true
  fi
fi

echo "Update complete"
REMOTE_SCRIPT
)"

# Pass the script as an argument instead of on stdin so `ssh -t` can attach a
# terminal for interactive sudo password prompts.
script_b64="$(printf '%s\n' "$remote_script" | base64 | tr -d '\n')"
remote_cmd="bash -c \"\$(printf '%s' '$script_b64' | base64 -d)\" --$remote_args"

echo "==> Updating server"
ssh -t "$HOST" "$remote_cmd"
