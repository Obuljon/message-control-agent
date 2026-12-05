# ADR 0002: Single-process Tauri runtime for the MVP

- Status: Proposed by the planning package; accepted for Phase 0 scaffolding
- Date: 2026-12-05

## Decision

Start with one Tauri process containing the Tokio-capable Rust runtime. The
frontend can hide or close its window while the process remains responsible for
future scheduling and adapter work. Autostart, tray behavior and single-instance
enforcement are deferred to Phase 3 and are not represented as working features
in Phase 0.

## Alternatives considered

- A separately installed background daemon was deferred because it adds service
  installation, IPC authentication and lifecycle complexity before reliability
  measurements justify it.
- A hosted WALL-E service was rejected because local-first operation and no
  mandatory centralized backend are fixed product requirements.
- A web-only application was rejected because desktop lifecycle, local storage,
  keyring access and always-active session behavior are required.

## Rationale

This is the smallest cross-platform shape that can support an always-active
logged-in-session application without requiring a separately installed daemon.

## Constraints

The process must remain fail-closed, must not expose an unauthenticated TCP
service, and must not claim 24/7 behavior when the operating system is asleep,
logged out or shut down. If reliability measurements later justify a daemon,
that change requires a new ADR and authenticated OS-local IPC.

## Consequences

The MVP has one lifecycle owner and avoids an extra installed service, but the
single process must be tested for window hiding, restart recovery and graceful
shutdown on all supported operating systems. Desktop runtime behavior remains
unverified until native smoke tests are available.
