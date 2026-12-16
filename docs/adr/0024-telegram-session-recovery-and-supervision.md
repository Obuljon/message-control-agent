# ADR-0024: Gate-aware Telegram session recovery and bounded observation

- Status: accepted for the Telegram authentication lifecycle implementation
- Date: 2026-12-10

## Context

WALL-E already owns one official TDLib 1.8.71 runtime with account-scoped
session directories and vault-backed database keys. Previously, persisted
account profiles were not initialized after application restart, and the
frontend had no normalized authenticated-account identity or observed TDLib
connection state.

Adding another MTProto runtime or an application-managed network retry loop
would duplicate TDLib responsibilities and weaken session ownership.

## Alternatives considered

1. Keep manual account initialization only. This preserves the gate but does
   not provide the required restart recovery experience.
2. Add a second Telegram client/runtime for recovery or reconnect. Rejected
   because it duplicates authorization, session files, updates and security
   boundaries.
3. Add a bounded lifecycle supervisor around the existing TDLib receive path
   and enable recovery only behind the existing explicit gate. Selected.

## Decision

The desktop composition layer passes a recovery configuration to the existing
`TelegramLifecycle`. When the debug authorization gate is explicitly enabled,
the lifecycle loads persisted Telegram accounts after protected storage and
native TDLib readiness, retrieves each account's vault key, and initializes the
existing account-scoped session. Recovery is idempotent, serialized, and never
deletes or overwrites session files. Missing keys and initialization failures
remain sanitized account-level errors and never grant chat access.

The lifecycle owns one bounded supervisor task. It observes TDLib authorization
and connection-state updates through the existing transport queue and uses the
existing cancellation token during shutdown. TDLib remains responsible for
network reconnect behavior; WALL-E does not perform blind retries or create a
second connection mechanism.

The normalized `TelegramAccountInfo` model is obtained from TDLib `getMe` only
after `authorizationStateReady`. Tauri exposes only this typed model, never raw
TDLib JSON, API credentials, session data, login codes, or passwords.

## Consequences

- Authorized sessions can recover automatically during an explicitly approved
  debug run without re-entering credentials.
- Ordinary startup remains default-deny and does not open personal sessions.
- Connection and authorization state can be presented without React becoming
  the source of truth.
- TDLib update queues remain bounded; consumers must continue draining message
  updates through the existing account-scoped operations.
- Durable cursor persistence and richer reconnect policy remain future work.
- Real authorization, cross-platform native evidence and GUI acceptance remain
  release blockers.

