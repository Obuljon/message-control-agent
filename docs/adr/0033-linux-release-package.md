# ADR-0033: Linux release package with live Telegram sign-in

- Status: proposed (owner decisions, 2026-12-12; review pending)
- Date: 2026-12-12
- Changes: the release-build Telegram gate (ADR-0021/0022 era) and the
  AGENTS.md milestone gate for live Telegram authentication

## Context

The owner wants WALL-E compiled and installable. Until now release builds
blocked live Telegram authorization and did not carry the application's
Telegram API values, so an installed app could not sign in. Asked, the owner
chose: open Telegram sign-in in release builds, compile the API values in at
build time, and package Linux only for now.

## Decision

1. **Gate.** Debug builds keep the explicit opt-in
   (`WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1`). Release builds are open unless
   the variable is `0`. Every other readiness check stays: application
   configuration, SQLCipher storage, the OS credential vault, the verified
   TDLib client and the runtime state, all fail closed.
2. **API values.** `scripts/build-linux-release.sh` reads the API ID and hash
   from the environment or the repository `.env` (never printed) and exports
   `WALLE_BUILD_TELEGRAM_API_ID` / `WALLE_BUILD_TELEGRAM_API_HASH`; the app
   reads them with `option_env!` only when the process environment has no
   values. Release builds still never load a `.env` at run time.
3. **Package.** `tauri.linux.conf.json` turns bundling on for `deb` only,
   ships the source-built `.native/tdlib-build/libtdjson.so` as the resource
   `tdlib/libtdjson.so` (where `configured_tdlib_path` looks in release),
   declares `libssl3`, `zlib1g`, `libstdc++6` and a Secret Service provider,
   and uses `linux/wall-e.desktop` with `StartupWMClass=wall-e-desktop` so
   the dock matches the window. A packaged install under `/usr` does not
   write the per-user desktop entry (no duplicate launcher).
4. **Not in scope.** Windows and macOS packages, AppImage (its tooling is
   downloaded at build time), signing and CI publishing.

## Consequences

- The `.deb` contains the Telegram API hash; anyone with the package can
  extract it. The package is for the owner's own machines and must not be
  published.
- The package is unsigned and built from the owner's local TDLib build
  (TDLib 1.8.71, Ubuntu 22.04 libraries); other distributions may need a
  matching OpenSSL 3.
- Native Windows/macOS evidence and signed packaging remain release-process
  blockers for any public distribution.
