# Phase 2 implementation report — Universal Messenger Engine

Date: 2026-12-06  
Branch: `feat/phase-2-messenger-engine`  
Base: finalized Phase 1 `821cd35`

Commits:

```text
dc9ba31 docs: record Phase 2 engine report
092c6bc feat(core): expose Phase 2 runtime status
4f1878e test(runtime): verify storage-backed inbound processing
5e14cae feat(runtime): add mock-first messenger engine
882bf97 refactor(runtime): split messenger engine responsibilities
```

## Result

Phase 2 is implemented locally and remains pending owner review. The final
review of `8421271` found no critical or high-severity issues; `lib.rs` was
split into focused modules in `882bf97`. The engine is
mock-only. No real messenger account, credential, HTTP client, AI provider or
automatic live send was introduced.

## Implemented components

- `MessengerAdapter`: object-safe async adapter port with connect, disconnect,
  polling, capabilities and authorized text send.
- `AdapterRegistry`: one adapter per platform, duplicate registration rejection
  and explicit unsupported-platform errors.
- `SUPPORTED_PLATFORMS`: Telegram, WhatsApp, Instagram, Viber, MAX and Mock.
- `ConnectionState` and `ConnectionManager`: validated lifecycle transitions,
  failure/auth-required state recording and account-scoped state.
- `RuntimeSupervisor`: Tokio `JoinSet`, child cancellation tokens, bounded
  inbound channel, cursor propagation and graceful task joining.
- Inbound processing: normalized updates are handed to the Phase 1 event port,
  preserving transactional deduplication.
- Outbound processing: exact scope match, policy authorization, capability
  check, idempotent outbox intent, then adapter I/O. Ambiguous delivery is an
  explicit result and is never blindly retried.
- `MockMessengerAdapter`: synthetic queued inbound updates and captured sends.

## Dependency graph

```text
wall-e-runtime
├── wall-e-core       domain models, policy and repository ports
├── tokio             bounded channels, JoinSet and timers
├── tokio-util        cancellation tokens
└── async-trait       object-safe async adapter port

wall-e-storage ─── wall-e-core
Tauri shell ────── wall-e-runtime + wall-e-core
```

The core does not depend on runtime, storage, Tauri or adapter code.

## Patterns and justification

- Ports and Adapters: supports Mock now and independently reviewed live
  adapters later.
- Registry: centralizes platform substitution and duplicate prevention.
- State machine: rejects unsafe connection lifecycle transitions.
- Supervisor/structured concurrency: every poll task is owned, bounded and
  joined through explicit cancellation.
- Transactional outbox: durable intent precedes adapter I/O.
- Policy object: authorization remains pure and default-deny.

## Verification

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked` | PASS — core 6, runtime 7, storage 6 |
| `bun install --frozen-lockfile` | PASS |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS — Linux |
| Secret-pattern scan | PASS — no suspicious literals |
| `bun pm untrusted` | PASS — zero untrusted dependencies |

The first full Rust attempt hit `No space left on device` during generated
Tauri artifacts. Only Cargo's reproducible `target/` artifacts were removed;
the complete gate was then rerun successfully.

## Security and isolation review

No credentials or personal messages are present. Outbound requests must match
their policy target exactly; unknown capabilities, unsupported platforms,
missing consent, stale generations and disabled policies deny. Storage scope is
account/chat isolated. Queue capacity is explicit. Cancellation is propagated to
owned poll loops. Unknown delivery is not automatically retried.

## Remaining blockers

- Live adapters remain unimplemented by design and require separate official
  policy, eligibility, credential and rate-limit reviews.
- Native Windows/macOS CI and desktop lifecycle smoke tests are not available in
  this Linux session.
- `cargo audit`, `cargo deny`, Gitleaks, Trivy and OSV Scanner are unavailable.
- Phase 3 runtime/platform lifecycle work is not started.

## Phase 3 readiness

The engine is ready as a mock foundation for owner review. Phase 3 should add
platform lifecycle behavior only after review of this branch; it must preserve
single-process ownership, graceful shutdown and least-privilege capabilities.
