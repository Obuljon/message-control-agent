# ADR-0008: Phase 3 single-process desktop lifecycle

- Status: accepted for Phase 3
- Date: 2026-12-06

## Context

WALL-E must remain active while its window is hidden, start only with explicit
user opt-in, avoid duplicate supervisors and stop safely on quit, logout or
shutdown. The product requirements prefer the existing Tauri process over a
separate daemon.

## Alternatives

1. Spawn a separate daemon. This adds authenticated IPC, packaging and profile
   ownership complexity before reliability evidence requires it.
2. Let React own lifecycle state. This fails when the window closes and weakens
   the permission boundary.
3. Keep lifecycle state and background ownership in Rust/Tauri, using official
   Tauri plugins for OS integration.

## Decision

Use one Tauri process with a Rust-owned runtime controller and a managed
background supervisor. Register the official single-instance plugin first,
autostart and notification plugins behind opt-in settings, and the official
window-state plugin for restoration. Use the built-in Tauri tray API. Close
requests hide the main window unless the user explicitly quits. The emergency
stop is a persistent fail-closed latch for the current runtime and requires an
explicit reset command.

The official plugins currently require Rust 1.94, so the workspace MSRV is
updated from 1.85 to 1.94 and the installed Rust 1.99 toolchain is verified.

## Consequences

The app remains local and single-process, with native platform behavior delegated
to maintained official components. Linux tray behavior and notification support
still require native smoke testing. Settings persistence is deliberately narrow
and excludes credentials and message bodies. A future daemon would require a
new ADR and authenticated OS-local IPC.
