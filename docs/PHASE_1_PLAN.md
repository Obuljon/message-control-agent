# Phase 1 implementation plan — Core and storage

Status: implemented locally on `feat/phase-1-core-storage`; Phase 1 remains
pending owner review. This plan is intentionally limited to
the roadmap's Core/storage milestone. No implementation work is authorized by
this document.

## Global rules

- Domain code must not depend on Tauri, SQLx, messenger SDKs or AI provider SDKs.
- Concrete infrastructure stays behind explicit domain/application ports.
- Remote identifiers remain opaque strings; timestamps use RFC3339 UTC plus an
  explicit IANA timezone where recurrence needs it.
- Default-deny policies, consent scope and exact account/chat binding are core
  invariants, not UI behavior.
- Tests use synthetic data, injected clocks/IDs and deterministic fakes. No live
  accounts, real messages, network or external AI calls.
- Each subphase is a reviewable change with one proposed Conventional Commit.
  The commit is created only after its checks pass and the owner-approved Git
  workflow is followed.

## 1.1 Domain Models

Objective: define the smallest normalized domain model for accounts, chats,
contacts, messages, tasks, runs, notifications, policies and provider metadata.

Expected files: `crates/wall-e-core/src/models.rs`, `ids.rs`, `events.rs`,
`errors.rs`, module exports and focused unit tests.

Responsibilities: model lifecycle and immutable facts; distinguish local IDs from
opaque remote IDs; encode direction, origin, capability and delivery states.

Dependency rules: core depends only on stable serialization/time/value crates;
no Tauri, SQLx, HTTP or platform SDK.

Patterns: value objects, discriminated state enums, Ports and Adapters boundary.

Acceptance: valid states are representable, invalid combinations are rejected,
unknown forward-compatible fields are handled safely, and serialization is
stable and documented.

Tests: round-trip serialization, opaque large remote IDs, state transitions,
unknown-field tolerance and rejected unknown actions.

Security: no secret or raw prompt fields in ordinary models; message content is
untrusted and audit events exclude bodies by default.

Commit: `feat(core): define normalized domain models`

## 1.2 Value Objects

Objective: make identifiers, timestamps, timezones, cursors, idempotency keys,
policy generations and bounded text explicit validated types.

Expected files: `crates/wall-e-core/src/value_objects.rs`, validation errors and
unit tests.

Responsibilities: enforce size, format, non-empty and canonicalization rules at
trust boundaries without changing user-visible content unexpectedly.

Dependency rules: validation remains pure and independent of storage/transport.

Patterns: value object, newtype, parse-don't-validate.

Acceptance: invalid IDs/cursors/timezones/limits fail with typed errors; remote
IDs never pass through numeric conversion.

Tests: boundary lengths, Unicode, malformed inputs, RFC3339/timezone behavior and
stable equality/hash semantics.

Security: prevent oversized payloads, path-like identifiers and secret values
from being echoed in errors or logs.

Commit: `feat(core): add validated value objects`

## 1.3 Application Ports

Objective: define use-case-facing ports for repositories, clock, ID generation,
secrets, notification sink and policy evaluation without implementing them.

Expected files: `crates/wall-e-core/src/ports.rs` or the smallest justified
application crate, plus contract fixtures.

Responsibilities: specify inputs, outputs, error semantics, idempotency and
transaction boundaries.

Dependency rules: ports depend inward on core types; adapters depend on ports.

Patterns: Dependency Inversion, Ports and Adapters, Strategy only where a second
implementation is required.

Acceptance: every port has one clear owner and no generic raw DB/HTTP/shell API;
interfaces support deterministic fakes and cancellation where needed.

Tests: contract tests for fake implementations, idempotency and cancellation
semantics.

Security: ports cannot authorize arbitrary recipients or expose secret material.

Commit: `feat(core): define application ports`

## 1.4 Typed Errors

Objective: establish explicit error taxonomy and safe mapping across core,
storage and Tauri boundaries.

Expected files: `crates/wall-e-core/src/error.rs`, storage error module and
command mapping tests.

Responsibilities: distinguish authorization, validation, conflict, transient,
permanent, unknown-delivery, cancellation and infrastructure failures.

Dependency rules: domain errors remain dependency-light; SQLx/Tauri errors are
translated at the outer boundary.

Patterns: typed error enum, error-source chaining, boundary mapping.

Acceptance: no stringly typed control flow; errors are actionable without
revealing secrets or private message content.

Tests: source preservation, sanitized serialization, retry classification and
permission-denied mapping.

Security: avoid leaking SQL, endpoint, credential, token or message contents.

Commit: `feat(core): define typed error taxonomy`

## 1.5 Event Contracts

Objective: define normalized inbound events, deduplication identity, cursor
updates and sanitized application events.

Expected files: `crates/wall-e-core/src/events.rs`, schema fixtures and contract
tests.

Responsibilities: distinguish remote event identity, local receipt time, source
timestamps, direction, reply references and historical versus live updates.

Dependency rules: event contracts are transport-neutral; no adapter SDK types.

Patterns: command/event boundary, immutable event record, versioned schema.

Acceptance: duplicate identity is explicit; unsupported actions are rejected;
event payloads are bounded and safe to emit to the frontend.

Tests: duplicate events, replay, missing fields, large IDs, ordering metadata,
serialization compatibility and sanitized event output.

Security: reject forged/unknown account scope and prevent cross-chat context
mixing.

Commit: `feat(core): define normalized event contracts`

## 1.6 Default-Deny Permission Policies

Objective: model policy, consent, capability and generation checks without
connecting any real account.

Expected files: `crates/wall-e-core/src/policy.rs` and application policy tests.

Responsibilities: default disabled automation, exact account/chat binding,
consent status, provider/platform capability gates, global pause and revocation.

Dependency rules: policy evaluation is pure and cannot send, call AI, access
storage directly or select arbitrary targets.

Patterns: policy object, guarded state transition, capability matrix.

Acceptance: unknown capability/consent/policy state denies; policy generation
changes invalidate queued actions; manual and automated operations are distinct.

Tests: every deny path, revocation race, global pause, wrong recipient, expired
consent, unknown capability and generation mismatch.

Security: this is the primary authorization boundary; no UI-only enforcement.

Commit: `feat(policy): add default-deny permission rules`

## 1.7 SQLite Infrastructure

Objective: add local SQLx SQLite connection setup and migrations without exposing
SQLx to domain code.

Expected files: `crates/wall-e-storage/`, migrations, connection/config module,
workspace manifest and synthetic database fixtures.

Responsibilities: OS-specific path supplied by the platform layer, foreign keys,
busy timeout, WAL where verified, migration versioning and safe initialization.

Dependency rules: storage implements core/application ports; core never imports
SQLx. No network calls in transactions.

Patterns: infrastructure adapter, unit-of-work transaction boundary,
repository foundation.

Acceptance: migrations apply cleanly to a new DB, foreign keys are enforced,
schema version is recorded, unsupported encryption state fails closed.

Tests: fresh migration, repeat migration, rollback/restore fixture, foreign-key
violation, concurrent connection behavior and clean shutdown.

Security: no plaintext secret fallback; database/keyring limitations documented;
test DBs contain synthetic data only.

Commit: `feat(storage): add SQLite infrastructure and migrations`

## 1.8 Repository Implementations

Objective: implement typed repositories for core tables and atomic operations.

Expected files: `crates/wall-e-storage/src/repositories/`, row mappings,
transactions and repository contract tests.

Responsibilities: persist accounts/chats/messages, inbound event deduplication,
policies, tasks, runs, outbox and audit records as introduced by the schema.

Dependency rules: repository methods expose domain types and typed errors, never
raw rows or database handles.

Patterns: repository, transactional outbox, optimistic revision/lease where
required by the task model.

Acceptance: duplicate event/outbox/notification keys are rejected or safely
deduplicated; task claim and outbox insert are atomic; pagination is stable.

Tests: CRUD contract, duplicate handling, transaction rollback, isolation,
cursor pagination, lease expiry and idempotent retry.

Security: exact account/chat scope, retention/deletion semantics, audit
redaction, no raw SQL or credentials crossing IPC.

Commit: `feat(storage): implement core repositories`

## 1.9 Integration and Isolation Tests

Objective: prove the core and storage boundaries together with deterministic
synthetic workflows.

Expected files: `tests/fixtures/`, `tests/integration/`, storage test helpers and
CI test configuration.

Responsibilities: verify core contracts against SQLite adapters and ensure no
real adapters, network or AI provider can be reached by default tests.

Dependency rules: tests may compose all Phase 1 crates but use fakes for every
external boundary.

Patterns: test fixture builder, fake clock, contract test, property-style table
tests where they improve coverage.

Acceptance: migrations/isolation/duplicate-event/policy tests pass deterministically
with no real data and no network.

Tests: crash/restart fixture, concurrent workers, cancellation before commit,
permission revoked between intent and send, retention/delete and migration
restore.

Security: run secret/log scans on fixtures and CI artifacts; prove denied actions
make no external call.

Commit: `test(storage): verify isolation and idempotency`

## 1.10 Architecture Review

Objective: review the completed Phase 1 boundary and decide readiness for mock
messaging in Phase 2.

Expected files: updated `docs/ARCHITECTURE_AUDIT.md`, ADRs, `docs/STATUS.md`,
security review notes and any justified follow-up.

Responsibilities: inspect dependency graph, error mapping, migration evidence,
policy gates, test evidence and unresolved questions.

Dependency rules: no adapter/AI/Tauri dependency may enter domain crates; any
exception requires a new ADR and owner approval.

Patterns: architecture review checklist, evidence-based quality gate.

Acceptance: all Phase 1 gates are PASS or explicitly BLOCKED with owner-visible
reason; no unsupported feature is marked ready; Phase 2 scope is clear.

Tests: full repository verification, dependency/license/security checks and
native checks applicable to changed code.

Security: threat-model review confirms no secrets or real data entered tests,
logs, fixtures or artifacts.

Commit: `docs: record phase one architecture review`
