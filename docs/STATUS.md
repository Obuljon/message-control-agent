# Implementation status

- State: PHASE_2_IMPLEMENTED_PENDING_OWNER_REVIEW
- Date: 2026-12-06
- Branch: `feat/phase-2-messenger-engine`
- Baseline: `3a71c7b`
- Current milestone: Phase 2 — Universal Messenger Engine

## Completed

Phase -1 and Phase 0 were preserved. Phase 1 subphases 1.1–1.10 are implemented
locally: typed core models and identifiers, value validation, repository ports,
typed errors, normalized inbound events, default-deny policies, SQLx SQLite
infrastructure, migrations, typed repositories for core records/outbox/audit,
synthetic isolation tests, ADR and architecture review.

No real messenger integrations, external AI calls, production credential
storage, centralized backend or automatic sending were introduced.

Phase 2 adds adapter contracts, a capability registry, connection state machine,
connection manager, bounded Tokio supervisor, cancellation, normalized inbound
processing, authorized outbox-backed outbound processing and a synthetic Mock
adapter. Telegram, WhatsApp, Instagram, Viber and MAX remain stable identifiers
without live adapters.

Phase 2 finalization review found no critical or high-severity issues. Runtime
responsibilities were split into focused modules in `882bf97`.

## Database schema

Migration `0001_initial.sql` defines accounts, chats, contacts,
contact_identities, messages, consents, chat_policies, providers, sync_cursors,
inbound_events, tasks, task_runs, outbox, notifications, ai_runs, audit_events
and settings. Foreign keys are enabled; file databases use WAL and a five-second
busy timeout. Account/chat composite constraints prevent cross-account rows.

## Verification evidence

| Check | Result |
|---|---|
| `cargo fmt --all` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test -p wall-e-core` | PASS — 6 tests |
| `cargo test -p wall-e-runtime` | PASS — 7 tests |
| `cargo check -p wall-e-storage` | PASS |
| `cargo test -p wall-e-storage` | PASS — 6 integration tests |
| `cargo test --workspace --locked` | PASS — core 6, runtime 7, storage 6 |
| `bun install --frozen-lockfile` | PASS |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS — Linux debug executable |
| Native Windows/macOS CI | NOT RUN — requires hosted runners |

Security tools unavailable in the environment remain explicitly unclaimed
rather than treated as passing.

## Security review

PASS for the implemented local scope: no secrets or real accounts in fixtures;
credential fields are references only; default-deny policy checks exact account,
chat, recipient, consent, capability and generation; duplicate events are
idempotent; event/message/cursor writes are transactional; domain code has no
SQLx/Tauri dependency. SQLite encryption, OS keyring, retention/deletion,
signing and live adapter policy review remain open release decisions.

## Remaining blockers

- Native Windows/macOS CI and desktop lifecycle smoke tests are not verified in
  this Linux session.
- Task scheduling, notification execution and live adapters remain later
  application/platform concerns.
- `cargo audit`, `cargo deny`, gitleaks, Trivy and OSV Scanner are not installed.
- Phase 2 requires owner review; no remote push or merge was performed.

## Proposed Phase 2 plan

Owner review should confirm the Phase 1 contracts and authorize the next roadmap
milestone. Phase 2 should introduce application use cases and deterministic
runtime orchestration around these ports, still using mock adapters and no live
messenger or AI credentials.
