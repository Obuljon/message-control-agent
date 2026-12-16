#!/usr/bin/env bash
# Builds the Linux .deb package (ADR-0033). Telegram API values are read from
# the process environment or the repository .env and compiled into the binary;
# they are never printed. The TDLib library must already be source-built in
# .native/tdlib-build.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tdlib="$root/.native/tdlib-build/libtdjson.so"

read_env_value() {
  local name="$1"
  [ -f "$root/.env" ] || return 0
  grep -E "^${name}=" "$root/.env" | tail -n 1 | cut -d= -f2- | sed -e 's/^"//' -e 's/"$//' -e "s/^'//" -e "s/'$//"
}

api_id="${WALLE_TELEGRAM_API_ID:-$(read_env_value WALLE_TELEGRAM_API_ID)}"
[ -n "$api_id" ] || api_id="$(read_env_value TG_API_ID)"
api_hash="${WALLE_TELEGRAM_API_HASH:-$(read_env_value WALLE_TELEGRAM_API_HASH)}"
[ -n "$api_hash" ] || api_hash="$(read_env_value TG_API_HASH)"

if [ -z "$api_id" ] || [ -z "$api_hash" ]; then
  echo "build-linux-release: Telegram API ID or hash is missing (.env or environment)" >&2
  exit 1
fi
if ! [[ "$api_id" =~ ^[0-9]+$ ]]; then
  echo "build-linux-release: the Telegram API ID must be a number" >&2
  exit 1
fi
if [ ! -f "$tdlib" ]; then
  echo "build-linux-release: TDLib is missing at .native/tdlib-build/libtdjson.so" >&2
  exit 1
fi

export WALLE_BUILD_TELEGRAM_API_ID="$api_id"
export WALLE_BUILD_TELEGRAM_API_HASH="$api_hash"
unset api_hash

cd "$root/apps/desktop"
bun run tauri build --bundles deb --config src-tauri/tauri.deb.conf.json "$@"

echo "build-linux-release: packages are in target/release/bundle/deb"
