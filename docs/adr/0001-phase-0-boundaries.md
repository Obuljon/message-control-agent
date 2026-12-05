# ADR 0001: Phase 0 boundaries

- Status: Accepted for Phase 0
- Date: 2026-12-05

## Context

WALL-E needs one shared Rust business-logic layer and a Tauri desktop shell. The
repository is an empty implementation workspace, so the first change must make
the boundaries explicit without pretending that adapters, storage, AI or
platform lifecycle behavior already work.

## Decision

- `wall-e-core` owns UI-independent serializable contracts.
- `wall-e-runtime` owns the application runtime boundary and does not depend on
  Tauri or the frontend.
- `apps/desktop/src-tauri` is the Tauri IPC and lifecycle shell.
- `apps/desktop/src` is presentation only and may request sanitized status via
  Tauri commands.
- Phase 0 exposes a mock-only, fail-closed runtime status. No network client,
  account credential, real adapter, database, AI provider or automatic action is
  included.

## Alternatives considered

- A single Tauri crate containing domain logic was rejected because it would
  couple business rules to the desktop shell and make non-UI tests harder.
- A large set of empty crates for every future roadmap phase was rejected as
  premature structure without current behavior to justify it.
- A separate daemon was deferred; it needs reliability evidence and a new ADR.

## Consequences

This keeps the initial workspace small and testable while leaving room for the
documented storage, task, AI, adapter and platform modules. The first real data
model and persistence work belongs to Phase 1; mock messaging belongs to Phase 2.

The boundary adds a small amount of composition code, but prevents the UI from
becoming a second authority and keeps future adapters replaceable.

## Revisit when

Revisit the crate split if integration tests show that a separate headless daemon
or authenticated OS-local IPC is required. That is not a Phase 0 decision.
