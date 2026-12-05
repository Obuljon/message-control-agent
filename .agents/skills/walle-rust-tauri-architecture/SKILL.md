---
name: walle-rust-tauri-architecture
description: "Review or implement WALL-E Rust/Tauri architecture using SOLID, clean boundaries, async safety, and typed IPC."
---

# WALL-E Rust/Tauri architecture

Use this skill for architecture, module boundaries, Tauri commands, Rust async
work, React/TypeScript IPC contracts, or design-pattern decisions in WALL-E.

## Non-negotiable ownership

- Rust owns domain state, permissions, persistence, scheduling, secrets,
  networking, and long-running work.
- Tauri is a thin composition and IPC adapter. Commands validate input, call a
  use case, and map typed errors; they do not contain business rules.
- React/TypeScript owns presentation and client-only state. It never becomes the
  authority for permissions, credentials, task execution, or remote IDs.
- Keep core logic independent of Tauri and webview types so it can be tested
  without a desktop window.

## Design rules

- Apply SOLID when it clarifies ownership or substitution; do not create
  abstractions without a real second implementation or testing boundary.
- Prefer Clean Architecture dependency direction: domain/core <- use cases <-
  adapters/composition. Infrastructure depends inward, never the reverse.
- Apply KISS, DRY and YAGNI together: keep the simplest design that preserves
  invariants, remove only genuine duplication, and defer speculative extension
  points until a second implementation or concrete requirement exists.
- Prefer small explicit types, enums and `Result` errors over strings, booleans,
  unchecked JSON or hidden global state.
- Use dependency inversion for clocks, stores, adapters, providers and OS
  services. Inject fakes in deterministic tests.
- Use established patterns only when they reduce coupling: ports and adapters,
  repository, state machine, transactional outbox, and command/event boundary.
  Document the problem and consequence in an ADR for material choices.
- Keep async loops cancellable, bounded, observable and restart-safe. Never hold
  a synchronous lock across `.await`; never perform network I/O inside a DB
  transaction.

## Tauri and frontend boundary

- Expose narrow, versioned request/response/event contracts. Remote IDs remain
  opaque strings; never coerce them into JavaScript numbers.
- Use least-privilege capabilities and a strict CSP. Do not expose generic shell,
  filesystem, SQL, HTTP or credential commands.
- Keep direct `invoke` usage behind typed frontend handlers. Test domain behavior
  before transport wiring and include a mock/fake for every boundary.
- Tauri setup hooks are synchronous composition boundaries. When they start
  async runtime work, obtain the existing Tauri runtime handle in the desktop
  layer and inject it into runtime-independent components; never call
  `tokio::spawn` from a setup hook without an entered runtime.
- A desktop initialization change requires a real Linux/macOS/Windows startup
  smoke test where the runner supports it. Build success alone is not startup
  evidence.
- Recheck permissions immediately before every outbound operation. AI output is
  untrusted data and cannot choose recipients, permissions or tools.

## Required review output

For an architecture change, report the owner of each state value, dependency
direction, affected boundary, alternatives rejected, failure/cancellation
behavior, security implications, and exact verification commands. Stop and add
an ADR when the change affects process model, storage encryption, public
contracts, account eligibility, or release/signing policy.
