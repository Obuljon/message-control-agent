# Engineering standards

Status: required project standard, prepared during Phase -1 on 2026-12-06.

These standards preserve the product requirements in `WALL-E-Master-Plan.md`.
They govern implementation once the owner approves Phase -1 and work proceeds
to Phase 0 or later.

## Architecture and ownership

- Rust owns domain state, permissions, scheduling, storage, secrets and
  outbound operations. Tauri is an adapter and composition root.
- React/TypeScript is presentation. It may own transient UI state, but never
  authoritative permissions, credentials, task execution or remote IDs.
- Dependencies point inward: domain/core -> use cases -> adapters/infrastructure
  -> Tauri composition. Core crates do not depend on Tauri or the webview.
- Every state value has one authoritative owner. Cross-boundary values use
  explicit, versioned, serializable contracts and typed errors.
- Keep modules cohesive and APIs narrow. Add a crate, trait, store, pattern or
  dependency only when it isolates real I/O, supports a second implementation,
  or materially improves testability.

## SOLID, Clean Architecture and design principles

- Single Responsibility: one module should have one reason to change.
- Open/Closed: extend through stable domain contracts where variation is
  expected; do not pre-build speculative plugin systems.
- Liskov Substitution: fakes and adapters must preserve contract invariants,
  especially authorization, idempotency and error semantics.
- Interface Segregation: prefer small ports for storage, clocks, adapters,
  providers, notifications and secrets over omnibus services.
- Dependency Inversion: use cases depend on ports; concrete SQLx, OS, HTTP and
  Tauri code is wired at the composition boundary.
- KISS, DRY and YAGNI are applied together: remove duplication when behavior is
  truly shared, but keep separate concepts separate and defer unused variation.
- Prefer explicit state machines and enums over boolean combinations or hidden
  lifecycle rules.

## Rust

- Use Rust stable and the repository MSRV recorded in `Cargo.toml`.
- Prefer `Result` and typed error enums (`thiserror` for library boundaries);
  do not discard errors or use `unwrap`/`expect` on user, network, database or
  credential data paths.
- Make ownership, `Send`/`Sync`, cancellation and lock scope visible. Never hold
  a synchronous lock or database transaction across `.await`.
- Bound queues, retries, concurrency, payload size and context. Honor provider
  backoff and never blindly retry unknown delivery.
- Use `tracing` with redaction; never log secrets, message bodies or raw prompts
  by default. Avoid `unsafe`; any exception requires an ADR and security review.

## TypeScript and Tauri

- Keep `invoke` and event handling behind typed frontend wrappers. Validate all
  input in Rust at the trust boundary; reject unknown actions by default.
- Use strict TypeScript, stable opaque string IDs, explicit nullability and
  discriminated unions for state.
- Tauri capabilities are least-privilege. No generic shell, filesystem, SQL,
  HTTP or credential access is exposed to the frontend.
- Treat HTML, messages, model output, URLs and remote JSON as untrusted. Escape
  or validate before display/use, and disable unsafe navigation.

## Documentation and decisions

- Update `docs/STATUS.md` with actual commands, exit codes, skipped checks,
  risks and next steps after each milestone.
- Use `docs/adr/NNNN-*.md` for material choices. Each ADR must contain status,
  context, alternatives, decision, consequences and revisit conditions.
- Do not claim an integration, security property, encryption, platform support or
  release readiness from compilation alone.

## Mandatory quality gates

Before review, run the repository-native Rust and frontend format, lint, type,
test and locked-build commands. Changes affecting security, storage, adapters,
Tauri capabilities or release packaging also require the corresponding review
checklists in `docs/CODE_REVIEW.md` and `docs/SECURITY.md`.
