# WALL-E Telegram integration preparation report

- Status: adapter foundation complete; native transport intentionally gated
- Branch: `feat/phase-4-telegram-integration`
- Baseline: `8dd676f`
- Date: 2026-12-06

## Phase 4 finalization

The complete Phase 4 scope was reviewed on top of the latest startup evidence
commit `892aaad` and finalized in `8dd676f`. No critical or high-severity issue
remained. Phase 4 was fast-forwarded into local `main`; no remote push occurred.
MAX remains secondary and disabled by default because it is not registered in
the normal runtime. Its explicitly invoked commands and restricted bot adapter
remain available.

The owner-reported Linux GUI checklist is recorded in
[`docs/PHASE_4_REPORT.md`](PHASE_4_REPORT.md) as manual evidence: window,
runtime status, tray, pause/resume, emergency stop, close-to-tray, restoration
and explicit quit all worked. It is not represented as an automated pass.

## Library comparison and decision

Telegram's official API choices were compared against the required
personal-account scope:

| Option | Result | Reason |
|---|---|---|
| Official TDLib | Selected transport direction | Official asynchronous client surface, user authorization, chat/history/update support and Windows/macOS/Linux compatibility. |
| Official Bot API | Secondary only | Bot accounts do not provide the required personal-account scope. |
| `paper-plane-developers/tdlib-rs` | Not a direct dependency | Wrapper reviewed, but its documented TDLib version is stale for a new native integration. |
| Third-party prebuilt TDLib wrappers | Rejected for core | Binary provenance and update review are required before shipping native artifacts. |
| Grammers | Rejected | Upstream repository is archived. |
| Raw MTProto | Rejected | Unnecessary protocol and security-maintenance burden. |

The selected design is official TDLib's JSON C interface behind a
WALL-E-owned `TelegramTransport` port. The current crate contains no native
TDLib dependency, no prebuilt binary and no live network implementation. A
future native transport must pin an official source revision, build from source
on all three target platforms, complete package/provenance review and pass the
encrypted sensitive-data gate before enabling authentication.

Official references are maintained in
[`docs/TELEGRAM_INTEGRATION_PLAN.md`](TELEGRAM_INTEGRATION_PLAN.md) and
[`docs/adr/0013-telegram-client-transport.md`](adr/0013-telegram-client-transport.md).

## Implemented functionality

- `TelegramAdapter<S, T>` implements the existing `MessengerAdapter` contract.
- `TelegramTransport` isolates protocol and native TDLib details.
- Typed authorization states map only `Ready` to `Connected`.
- API hash and TDLib database-key lookups use the existing `CredentialStore`
  port with account-scoped keys.
- Chat discovery, normalized synthetic incoming events and opaque cursors are
  transport-backed; no production message is written to ordinary SQLite.
- Authorized outgoing text preserves the existing `AuthorizedSend` and explicit
  `RemoteTarget` boundary.
- Flood waits, auth, permission, timeout, network, cancellation, malformed
  response and ambiguous delivery outcomes map to sanitized runtime errors.
- `MockTelegramTransport` provides deterministic no-network fixtures.
- The desktop exposes a typed, truthful `disabled` Telegram status. Connect and
  disconnect controls remain disabled until native TDLib is implemented.

## Architecture and dependency graph

```text
wall-e-core
  ├── CredentialStore, SecretValue, AccountId, RemoteTarget, events
  └── default-deny policies and repository ports
       ↑
wall-e-runtime
  ├── MessengerAdapter, ConnectionManager, RuntimeSupervisor, outbox boundary
  └── cancellation and typed adapter errors
       ↑
wall-e-adapter-telegram
  ├── TelegramAdapter<S, T>
  └── TelegramTransport ← future official TDLib JSON C implementation
       ↑
wall-e-desktop
  ├── disabled/sanitized Telegram status command
  └── React presentation with no secret or fake-success state
```

Dependency direction remains inward. The adapter has no Tauri dependency; the
desktop composition layer does not instantiate it because the production native
transport is not enabled. The runtime supervisor owns polling futures and
cancellation; native transports must use bounded operations and honor future
drop during shutdown.

## Design patterns

- Ports and Adapters: `TelegramTransport` keeps TDLib/protocol concerns outside
  the universal runtime contract and makes synthetic testing deterministic.
- Adapter: `TelegramAdapter` maps Telegram authorization, updates and errors to
  WALL-E's stable types.
- Capability object: receive, text-send and chat-list support are explicit and
  can be denied independently by runtime registration.
- State mapping: TDLib authorization states cannot be treated as connected
  until `Ready`.
- Fail-closed boundary: missing vault values, invalid settings, malformed
  events and unsupported transport states stop the operation.

No service locator, event bus, retry framework or native abstraction was added
without a concrete current use case.

## Security and policy review

- No real credentials, Telegram sessions, phone numbers, login codes, 2FA,
  personal messages or external AI calls were used.
- API hashes and TDLib database keys are referenced through the existing native
  vault port; values are borrowed into transport calls and never returned by
  the adapter or IPC.
- Account IDs are required for every connection, update, chat and send path;
  explicit remote targets are preserved before dispatch.
- Unknown delivery is not converted into an automatic resend.
- Telegram-originated data is not sent to AI and ordinary SQLite remains
  blocked for real personal messages until ADR-0010's encryption gate passes.
- The desktop status command returns only sanitized constants and does not
  expose credential/session controls that cannot function yet.

## Verification

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked` | PASS — 46 tests |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS — Linux debug executable |
| Default `bun run tauri dev` | BLOCKED — port 1420 occupied before app launch |
| Temporary-port real Linux Tauri launch | PASS — process launched and remained alive for bounded run; no startup panic |
| Native GUI interaction for this Telegram change | NOT RUN — no native app surface exposed to automation; owner manual Phase 4 checklist remains separately recorded |
| Windows/macOS desktop smoke | NOT RUN — native runners unavailable |
| Advisory scanners (`cargo audit`, `cargo deny`, Gitleaks, Trivy, OSV) | NOT AVAILABLE — not installed |

## Changed files

- `adapters/telegram/Cargo.toml`: Telegram adapter package metadata and
  dependency boundary.
- `adapters/telegram/src/lib.rs`: typed transport, adapter, normalization,
  secure credential lookup, mock transport and nine synthetic tests.
- `Cargo.toml`, `Cargo.lock`: workspace membership and locked dependency graph.
- `apps/desktop/src-tauri/src/lib.rs`: sanitized `get_telegram_status` command.
- `apps/desktop/src/lib/runtime.ts`: typed Telegram IPC wrapper.
- `apps/desktop/src/App.tsx`: Telegram-first status and disabled-control panel.
- `docs/TELEGRAM_INTEGRATION_PLAN.md`: research, capability gates and roadmap.
- `docs/adr/0013-telegram-client-transport.md`: selected transport ADR.
- `docs/PHASE_4_PLAN.md`, `docs/STATUS.md`, `AGENTS.md`: milestone, roadmap and
  engineering-gate updates.

## Remaining blockers and readiness

- Native TDLib source build and small audited FFI layer are not implemented.
- Official `api_id` ownership/disclosure, login UX, session lifecycle and
  cross-platform packaging require a dedicated security and policy review.
- Encrypted storage for real personal messages remains an ADR-0010 gate.
- Windows/macOS native desktop and credential-vault evidence remains pending.
- Advisory scanners are unavailable in this environment.

Phase 5 remains blocked. Phase 4 Telegram preparation is ready for owner review;
live-account authentication must remain a separately authorized follow-up.

## Actual Git history

The branch was created from the existing Phase 4 finalization commit and was not
merged or pushed:

```text
983c10d feat(telegram): add synthetic adapter boundary
38a9688 feat(desktop): expose disabled Telegram status
77ca33e docs(telegram): record integration decision and status
3ad4f38 test(telegram): verify lifecycle isolation boundaries
536fbad docs(telegram): record integration verification
95823bb fix(desktop): show Telegram account controls
```

The final working tree is clean at `95823bb`.
