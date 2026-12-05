---
name: walle-storage-testing
description: "Design WALL-E SQLite/SQLx persistence and deterministic TDD tests with migrations, isolation, and failure evidence."
---

# WALL-E storage and testing

Use this skill for SQLite schema, SQLx repositories, migrations, persistence
boundaries, test plans, or test implementation in WALL-E.

## Storage rules

- Keep repository ports and domain types separate from SQLx and SQLite details.
- Enable foreign keys, use transactions for event/cursor and task/outbox atomic
  changes, configure WAL/busy timeout only where verified, and keep network calls
  outside transactions.
- Use typed migrations committed to the repository. Every schema change requires
  migration tests, rollback/restore consideration, and explicit retention and
  deletion behavior.
- Treat remote identifiers as opaque strings and enforce uniqueness for inbound
  event IDs, task occurrence keys, outbox idempotency keys and notification
  deduplication keys.
- Do not claim ordinary SQLite is encrypted. Secrets belong in the OS keyring;
  production private-data storage remains blocked until the cross-platform
  encryption gate passes.
- Never put API keys, tokens, personal messages or local database files in test
  fixtures, logs, snapshots, diagnostics or CI artifacts.

## TDD and test design

- Start with a failing test for externally observable behavior, then implement
  the smallest change, then refactor only when the behavior is protected.
- Prefer fast deterministic unit tests with injected clocks, IDs, repositories,
  adapters and providers. No real sleeps, live accounts, real sends, network or
  external AI calls in default tests.
- Add integration tests for migrations, foreign-key isolation, duplicate-event
  rejection, transaction atomicity, restart recovery and idempotency.
- Test denial paths as first-class behavior: revoked consent, paused policy,
  wrong account/chat, stale reply, ambiguous correlation, unknown delivery,
  budget exhaustion and permission changes between generation and send.
- Use synthetic multilingual and adversarial inputs. Do not test by asserting
  implementation details when a state transition or contract is the real API.
- A green test command is evidence only for the exact command and environment
  recorded in `docs/STATUS.md`; skipped platform or security gates stay visible.

## Required test report

For each change, list the behavior under test, fixture privacy, deterministic
controls, exact commands, exit codes, pass/fail counts, skipped checks and any
unverified platform assumptions.
