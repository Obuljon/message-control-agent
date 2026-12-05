# Implementation status

- State: `PHASE_3_FINAL_REVIEW_PASSED_PENDING_LOCAL_MERGE`
- Date: 2026-12-06
- Branch: `feat/phase-3-background-runtime`
- Local `main`: `c3a2c5f` — Phase 2 finalized by fast-forward
- Phase 3 baseline: `c3a2c5f`

## Completed

Phase -1 and Phase 0 are preserved. Phase 1 provides typed domain identifiers,
repository ports, SQLx SQLite migrations, default-deny policy enforcement,
account/chat/recipient isolation, transactional event persistence, idempotent
outbox operations and synthetic tests.

Phase 2 provides adapter contracts, stable platform identifiers for Telegram,
WhatsApp, Instagram, Viber, MAX and Mock, capability and connection state,
bounded async supervision, cancellation, normalized inbound processing,
authorized outbox-backed outbound processing and a synthetic Mock adapter. The
Phase 2 review covered `8421271`, the SRP split in `882bf97` and the final
review commit `c3a2c5f`; no critical or high-severity issues remained, and
Phase 2 was fast-forwarded into local `main`.

Phase 3 provides a Rust-owned Always Active desktop lifecycle: lifecycle state
machine, managed background task, cancellation and join, opt-in autostart,
single-instance registration, tray controls, close-to-tray, window restoration
plugin wiring, status notifications, persistent non-secret runtime state,
pause/resume, emergency stop and typed Tauri commands. The runtime remains
Mock-only with no real accounts, live adapters, external AI or automatic sends.

Final review found no critical or high-severity issues. Regression fixes in
`0b2ee35` prevent autostart/settings desynchronization, project live background
health into status, and centralize typed frontend runtime commands.

## Database schema

Phase 3 does not change the Phase 1 schema. Migration `0001_initial.sql`
defines accounts, chats, contacts, contact_identities, messages, consents,
chat_policies, providers, sync_cursors, inbound_events, tasks, task_runs,
outbox, notifications, ai_runs, audit_events and settings. Foreign keys are
enabled; file databases use WAL and a five-second busy timeout. Composite
constraints and repository checks preserve account/chat/recipient isolation.

## Runtime state and persistence

The Tauri process owns one `RuntimeService` and one `BackgroundRuntime`. The
background task uses a Tokio cancellation token and owned join handle; it is
never detached. Close-to-tray hides the window without stopping the process.
Explicit quit and OS exit requests cancel and join the task before exit.

Autostart is disabled by default and is enabled only through the Rust command
that configures the platform launcher. Autostart launches with `--autostart`
and hides the window. The single-instance plugin is registered before the other
desktop plugins and focuses the existing window on a second launch.

Only autostart, close-to-tray, notification preference and `automation_paused`
are persisted in the platform application-data directory. Writes use a
temporary file followed by atomic replacement. Missing or invalid settings
fall back to safe defaults; paused automation is restored paused. No secrets,
session credentials or message content are written by Phase 3.

## Verification evidence

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo test --workspace --locked` | PASS — core 6, desktop 2, runtime 10, storage 6 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `bun install --frozen-lockfile` | PASS — no changes |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS — Linux debug executable |
| Native Windows/macOS desktop smoke tests | NOT RUN — requires native runners |
| `cargo audit`, `cargo deny`, Gitleaks, Trivy, OSV Scanner | NOT AVAILABLE — not installed |

The Linux Tauri build produced `target/debug/wall-e-desktop`. No unavailable
security scanner or native platform test is represented as a pass.

## Architecture and security review

No critical or high-severity issues remain in the reviewed Phase 3 scope.
Dependency direction remains inward: core contracts are UI-independent,
runtime owns policy and lifecycle behavior, and Tauri owns composition and OS
integration. The frontend is presentation only and cannot authorize arbitrary
paths, recipients, secrets or commands.

The default-deny policy and Phase 1 account/chat/recipient isolation remain
unchanged. Phase 2 outbox behavior still avoids unsafe automatic retries for
ambiguous delivery. Phase 3 rechecks the lifecycle state at command boundaries;
there are no live sends in this phase. Notification bodies are fixed status text
and are disabled by the persisted preference. Tauri capabilities contain only
the existing core set, with no shell, filesystem, HTTP or credential plugin
permissions exposed to the frontend.

The official Tauri desktop plugins require Rust 1.94; the workspace MSRV was
updated from 1.85 to 1.94 and the installed Rust 1.99 toolchain was verified.

## Disk management

The earlier full-gate failure was caused by Cargo build artifacts exhausting
the workspace filesystem, not by application data. A scoped `cargo clean` was
used against this repository's manifest and removed 13.1 GiB of generated
artifacts. Safe cleanup is `cargo clean --manifest-path /path/to/repository/Cargo.toml`
from outside the target directory, followed by the required gates. Do not
remove project files, user data, databases, credentials, or unrelated caches.

## Remaining blockers

- Native Windows and macOS lifecycle smoke tests remain outstanding.
- Linux tray, notification permissions and autostart behavior still need manual
  desktop-environment smoke coverage.
- Phase 4 task scheduling, durable run recovery and real notification flows are
  not implemented.
- Real messenger adapters, external AI providers, credential storage/keyring,
  encryption, signing and release packaging remain future security/release
  decisions.
- Dependency/advisory scanners listed above are unavailable in this session.

## Phase 4 readiness

Phase 3 final review passed and the branch is ready for local fast-forward
merge. Phase 4 may begin after native smoke coverage planning. It should add the scheduler using injected
clocks, durable task/run state, lease recovery, duplicate-run prevention,
missed-run policy and outbox integration while preserving the runtime's
pause/kill-switch and permission checks.
