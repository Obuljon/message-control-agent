# ADR-0044: Windows installer built on GitHub Actions

- Status: proposed (owner decision, 2026-12-14; review pending)
- Date: 2026-12-14
- Extends: ADR-0033 (Linux release package), ADR-0014 (TDLib native build)

## Context

The owner works on Linux and wants a ready-to-install Windows build of WALL-E
to send to a friend. ADR-0033 kept Windows out of scope.

Building the Windows app needs a Windows TDLib (`tdjson.dll` with OpenSSL and
zlib), the vendored OpenSSL of SQLCipher and the NSIS bundler. Cross-compiling
all of this from Linux (cargo-xwin, MinGW TDLib) is experimental in Tauri and
unproven for TDLib. The repository already runs CI on `windows-2022`.

The repository is public. Anyone signed in to GitHub can download a public
repository's workflow artifacts, and the installer carries the Telegram API
ID and hash compiled in (ADR-0033 point 2).

## Decision

1. A manual workflow, `.github/workflows/windows-installer.yml`
   (`workflow_dispatch` only), builds on `windows-2022`:
   - TDLib from the same pinned official commit as Linux
     (`d18edaa2992e9caf2968d44b5fb8bec52ebd1e66`) with vcpkg `gperf`,
     `openssl` and `zlib`; the result is cached per commit, so only the first
     run pays the long TDLib build;
   - `bun run tauri build --bundles nsis` with
     `WALLE_BUILD_TELEGRAM_API_ID`/`_HASH` from repository secrets.
2. `tauri.windows.conf.json` turns on the NSIS bundle (per-user install, no
   administrator rights; WebView2 bootstrapper when missing) and ships
   `tdjson.dll` as `tdlib/tdjson.dll` (where `configured_tdlib_path` looks)
   with its OpenSSL, zlib and Visual C++ runtime DLLs next to `WALL-E.exe`,
   where Windows looks for a DLL's dependencies.
3. The installer is uploaded only inside a 7z archive encrypted with the
   repository secret `WALLE_ARCHIVE_PASSWORD` (file names hidden too), kept
   for 3 days. The bare `.exe` is never uploaded.
4. Not in scope: code signing, macOS, publishing a release, automatic
   updates.

## Consequences

- The owner gets an installer without a Windows machine. The first run takes
  long (TDLib); later runs reuse the cached TDLib.
- The installer is unsigned: Windows SmartScreen warns ("More info" →
  "Run anyway").
- Like the `.deb`, the installer contains the Telegram API hash; whoever has
  the installer can extract it. Share it only with people you trust and
  never attach it to a public release.
- Nothing Windows-specific has been run yet (tray, autostart, global
  shortcut, keyring through Windows Credential Manager, TDLib loading). The
  first installs are the test; failures go to `docs/STATUS.md`.

## Revisit when

Windows builds are signed, published for other users, or the friend reports
Windows-specific problems.
