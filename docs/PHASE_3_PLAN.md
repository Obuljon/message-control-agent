# Phase 3 implementation plan — Always Active desktop runtime

Status: implemented on `feat/phase-3-background-runtime`; pending owner review.

## Scope

Phase 3 adds the single-process Tauri lifecycle around the Phase 2 runtime:
explicit runtime state, user-opt-in autostart, single-instance enforcement,
tray controls, close-to-tray, persistent safe settings, pause/resume,
emergency stop, notifications, health reporting, restart recovery and narrow
typed IPC. The messenger engine remains Mock-only and no AI calls are added.

## Design

- `wall-e-runtime` owns lifecycle state, settings validation, pause/resume and
  emergency-stop invariants.
- Tauri is the composition root for official autostart, single-instance,
  notification and window-state plugins.
- A managed background supervisor has a cancellation token and join handle; it
  is never detached.
- Rust persists only non-secret runtime settings using an application-data path
  and atomic replacement. Credentials and message content are not stored here.
- React exposes a small settings/status surface through typed request/response
  IPC. It is not an authorization authority.

## Acceptance tests

- State transitions, kill-switch latching, pause/resume and invalid commands.
- Settings round-trip and safe defaults.
- Background supervisor cancellation and graceful join.
- Single-instance, close-to-tray and tray command wiring compile on Linux;
  native smoke remains CI/manual evidence for Windows and macOS.
- Autostart is opt-in and disabled by default.
- Notifications contain status-only text and are disabled when settings deny.

## Explicit non-goals

No real messenger accounts, external AI, platform adapters, credentials,
installer signing, OS keyring or Phase 4 task scheduling.
