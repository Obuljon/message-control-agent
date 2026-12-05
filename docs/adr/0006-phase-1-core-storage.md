# ADR-0006: Phase 1 core and local storage boundary

- Status: accepted for Phase 1
- Date: 2026-12-06

## Context

WALL-E needs durable local state without a mandatory centralized backend. Account,
chat, recipient and event scope must be enforced consistently, while the domain
must remain independent of Tauri and SQLx.

## Alternatives

1. Put SQLx queries in the Tauri crate, coupling composition to storage.
2. Use an HTTP service or hosted database, violating local-first requirements.
3. Use domain ports with a dedicated SQLx SQLite adapter.

## Decision

`wall-e-core` owns validated identifiers, normalized models, event contracts,
policy evaluation and repository ports. `wall-e-storage` owns SQLx SQLite
connections, migrations, row mapping and transactions. File databases use WAL,
foreign keys and a busy timeout. Composite account/chat constraints and
`(account_id, remote_event_id)` uniqueness are mandatory.

Inbound event, message and cursor persistence is one transaction. Duplicate
events return a disposition without replaying side effects. Policies are
default-deny and load by the exact account/chat/recipient target. Outbox enqueue
is idempotent by key and audit records are append-only through typed ports.

## Consequences

The domain is portable and testable, while SQL and database errors stay in the
adapter. SQLite is not claimed to be encrypted; keyring integration and
credential storage remain later release decisions. Synthetic tests prove
isolation, rollback and duplicate handling. Task scheduling and notification
execution are intentionally deferred to the application/runtime phases.
