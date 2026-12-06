# ADR 0019: Persistent local task scheduler

- Status: Accepted for the Task Scheduler MVP
- Date: 2026-12-06

## Context

WALL-E needs one-time and recurring local tasks without introducing a daemon,
hosted queue or a second process. Tasks must survive restart, avoid duplicate
execution and remain controlled by the existing pause and emergency-stop gate.

## Decision

Use a scheduler-owned `scheduled_tasks` and `scheduled_task_runs` schema in the
existing protected SQLite database. The Rust runtime owns a bounded polling
supervisor and claims one due task in a transaction. A unique `(task_id,
scheduled_at)` constraint and the atomic task update prevent duplicate claims.
Recurring missed occurrences advance to the next future occurrence rather than
replaying a burst. Runs left in `running` state at restart become
`interrupted`; they are never automatically replayed.

Task actions are a closed enum: desktop notification, explicitly enabled
standalone AI prompt, and authorized synthetic messenger action. Real
messenger actions are not represented. The existing lifecycle `AutomationGate`
is checked immediately before execution and cancellation is propagated through
the existing runtime supervisor.

Schedule times are persisted as UTC instants with an IANA timezone label for
display and future edits. This makes timezone or DST changes deterministic:
existing occurrences do not silently move or replay; editing a task creates a
new next UTC instant. The MVP does not pretend to provide an embedded IANA
timezone database.

## Alternatives rejected

- A separate daemon or hosted queue: violates the local-first process model.
- Reusing the legacy account-bound `tasks` table: cannot represent standalone
  notifications and AI prompts without fake account/chat records.
- Blind replay of unfinished runs: unsafe for notifications, AI calls and
  future non-idempotent messenger actions.

## Consequences

The scheduler remains testable through repository, clock, gate and executor
ports. The UI can create, edit, enable, disable, cancel, delete and run tasks.
Desktop notification delivery and synthetic actions are available; external
AI and real messenger effects still require explicit configuration and remain
outside default tests.
