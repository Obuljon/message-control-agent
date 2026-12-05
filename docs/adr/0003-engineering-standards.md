# ADR 0003: Engineering standards and dependency direction

- Status: Proposed for owner review during Phase -1
- Date: 2026-12-06

## Context

WALL-E combines a Rust runtime, Tauri IPC, React/TypeScript presentation, local
SQLite persistence, external adapters and security-sensitive automation. Without
explicit standards, business logic could leak into the UI, tests could depend on
live services, and abstractions could grow ahead of actual requirements.

## Alternatives considered

- Framework-specific conventions alone were rejected because they do not define
  cross-layer ownership or the project's fail-closed security rules.
- A large enterprise architecture template was rejected as overengineering for
  a small modular monolith.
- No written standard was rejected because it makes reviews inconsistent and
  encourages undocumented architectural drift.

## Decision

Adopt the standards in `docs/ENGINEERING_STANDARDS.md`,
`docs/DESIGN_PATTERNS.md`, `docs/TESTING_STRATEGY.md`, `docs/CODE_REVIEW.md` and
`docs/SECURITY.md`. Use dependency inversion, narrow ports, explicit state
machines, deterministic tests and evidence-based quality gates. Require ADRs for
material architecture, security, storage, public contract, process-model and
release decisions.

## Consequences

The project gains consistent review language and safer boundaries, at the cost
of documenting decisions and maintaining a small amount of process. The rules
favor simple designs and do not require every principle or pattern to appear in
every module.

## Revisit when

Revisit after Phase 2 mock messaging and Phase 3 lifecycle tests if the standards
create measurable friction or fail to cover observed failure modes.
