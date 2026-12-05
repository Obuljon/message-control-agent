# ADR-0007: Phase 2 mock-first messenger engine

- Status: accepted for Phase 2
- Date: 2026-12-06

## Context

The messenger engine must support multiple platforms without putting platform
rules in the UI or allowing an adapter to bypass permission checks. Long-lived
work must stop predictably and must not grow memory without bound.

## Alternatives

1. Put one-off platform calls directly in Tauri commands. This duplicates policy
   checks and cannot supervise background work.
2. Create a separate daemon now. This adds IPC, packaging and lifecycle risk
   before reliability evidence exists.
3. Use adapter ports behind a runtime-owned registry and supervisor.

## Decision

Use a transport-neutral `MessengerAdapter` port. The registry owns one adapter
per platform. A connection state machine validates lifecycle transitions. The
runtime supervisor owns bounded channels, child task cancellation and joins.
Inbound updates are normalized and persisted through the Phase 1 event port.
Outbound sends require an `AuthorizedSend` produced by policy evaluation and
persist idempotent outbox intent before adapter I/O.

Only the Mock adapter is implemented. All other platforms are represented by
stable identifiers and explicit capability-denied entries. Unknown delivery is
never blindly retried.

## Consequences

The core remains independent of adapters and Tokio. Mock contract tests can
exercise isolation, backpressure and shutdown deterministically. Real adapters
will require separate official-policy, credential, rate-limit and platform
release reviews. The single-process runtime remains the Phase 2 process model.
