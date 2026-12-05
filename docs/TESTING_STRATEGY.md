# Testing strategy

Status: required strategy, prepared during Phase -1 on 2026-12-06.

The test pyramid follows risk: domain behavior first, persistence and adapters
next, UI and native lifecycle last. Default tests are deterministic, offline and
synthetic.

## Test levels

- Unit tests: pure domain rules, parsers, policy decisions, state transitions,
  recurrence calculations and error mapping.
- Repository integration tests: SQLx migrations, foreign keys, uniqueness,
  transactions, cursor/event atomicity, idempotency and restart recovery.
- Contract tests: messenger and AI adapter capabilities, normalized messages,
  typed IPC request/response/event schemas and error semantics.
- Application integration tests: use cases wired to fake repositories,
  providers, adapters, clocks and notification sinks.
- Frontend tests: pure view-model transformations, accessibility-critical UI
  behavior and safe fallback/error rendering.
- Native smoke tests: Tauri window, tray, autostart, single instance,
  notification permissions, sleep/resume, locale and graceful quit on each
  supported OS.
- Security tests: no-network denial paths, secret/log scans, capability review,
  prompt-injection isolation, recipient isolation, redaction and dependency
  audit.

## TDD loop

1. Define the user-visible behavior and failure behavior.
2. Write a failing test against the smallest stable interface.
3. Implement the smallest change that passes.
4. Refactor for clarity without changing behavior.
5. Add denial, duplicate, cancellation and restart cases where the operation is
   durable or external.
6. Record exact commands and evidence in `docs/STATUS.md`.

## Required test controls

Inject clocks, random/ID generation, repositories, adapters, providers,
notification sinks, OS services and network clients. Avoid real sleeps and use
bounded fake time. Default tests must never use real credentials, live accounts,
real sends, external AI, network access or private message content.

## High-risk scenarios

Test duplicate updates, ambiguous replies, wrong account/chat, revoked consent,
policy changes between generation and send, stale AI output, owner takeover,
unknown delivery, rate limits, retry exhaustion, offline recovery, clock/DST
changes, concurrent workers, DB crash, overlapping tasks, opt-out and global
pause. Prove that denied actions make no network call.

## Required commands

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check --workspace --locked
bun install --frozen-lockfile
bun run lint
bun run typecheck
bun run test
bun run build
bun run tauri build
```

Run native Tauri checks on Windows, macOS and Linux. A skipped platform is
reported as unverified, never as passed. Live integration tests are separate,
explicitly authorized and never part of default CI.
