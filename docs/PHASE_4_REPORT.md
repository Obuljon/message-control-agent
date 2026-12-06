# WALL-E Phase 4 implementation report

- Status: finalized and fast-forwarded into local `main`
- Final commit: `8dd676f`
- Review branch: `feat/phase-4-secure-max-integration`
- Baseline: `71161ba`; final local merge target: `8dd676f`
- Date: 2026-12-06

## Outcome

Phase 4 adds the secure credential boundary and the first restricted MAX Bot
API adapter. The implementation is bot-only, mock-transport tested and
fail-closed. It does not connect a real account, send a real message, call an
AI provider, persist a real personal message or provide a plaintext fallback.

The local `main` branch contains the reviewed Phase 3 baseline and Phase 4 was
fast-forwarded locally at `8dd676f`. Nothing was pushed remotely. MAX remains
secondary and is not registered in the default runtime; its commands are
explicitly user-invoked.

A post-implementation Linux startup smoke test exposed and then verified a
critical Tokio-context regression. The fix and evidence are recorded in
[`docs/RUNTIME_STARTUP_INCIDENT.md`](RUNTIME_STARTUP_INCIDENT.md). Phase 5 is
blocked until the owner reviews that incident.

## Architecture and dependency graph

```text
wall-e-core
  ├── CredentialStore, CredentialKey, SecretValue
  ├── RemoteTarget and domain identifiers
  └── policy and repository ports
       ↑
wall-e-platform ── keyring native stores + MockCredentialStore
       ↑
wall-e-adapter-max ── MessengerAdapter + MaxTransport + reqwest transport
       ↑
wall-e-desktop ── Tauri commands, OS-vault composition, React presentation
```

The dependency direction remains inward. Core has no Tauri, HTTP or operating
system dependency. The adapter depends on runtime contracts and core ports,
while the desktop shell composes platform services and exposes sanitized IPC.
The React layer only invokes typed command wrappers and never receives a
credential value.

## Changed files and responsibilities

- `crates/wall-e-core/src/credentials.rs`: validated credential keys, redacted
  and zeroizing secret values, and the `CredentialStore` port.
- `crates/wall-e-platform/src/credentials.rs`: native `keyring` store and
  deterministic available/unavailable mock store.
- `adapters/max/src/lib.rs`: MAX transport abstraction, reqwest implementation,
  typed HTTP errors, capability declaration, `/me` connection, authorized text
  send and synthetic update normalization.
- `crates/wall-e-core/src/models.rs`: explicit typed `RemoteTarget` binding.
- `crates/wall-e-runtime/src/adapter.rs`: typed adapter errors and remote target
  on authorized sends.
- `crates/wall-e-runtime/src/outbound.rs`: outbox account/chat scope validation
  before enqueue and adapter dispatch.
- `apps/desktop/src-tauri/src/lib.rs`: write-only MAX credential commands,
  sanitized connection status, and native-vault composition.
- `apps/desktop/src/App.tsx`: minimal MAX account setup UI with transient token
  input and no token display or persistence.
- `apps/desktop/src/lib/runtime.ts`: typed MAX IPC wrappers.
- `docs/PHASE_4_PLAN.md`, `docs/MAX_API_CAPABILITY_MATRIX.md`, and ADRs
  `0009`–`0012`: implementation scope, official MAX capability evidence and
  recorded architecture/security decisions.
- `AGENTS.md` and `docs/STATUS.md`: current milestone and verification state.

## Applied patterns and justification

- Ports and Adapters: `CredentialStore` and `MaxTransport` isolate policy from
  OS vaults and HTTP. This is necessary for platform compatibility and mock-only
  tests.
- Adapter: `MaxAdapter` translates the universal messenger contract into the
  documented MAX Bot API subset.
- Capability object: MAX explicitly denies production inbound polling and chat
  listing instead of exposing unsupported operations.
- State mapping: transport failures map to stable runtime errors without
  leaking response bodies or credentials.
- Idempotent boundary: credential deletion is safe to repeat and outbox
  enqueue remains the existing Phase 1 idempotency boundary.
- Fail-closed policy: missing credentials, unavailable vaults, unsupported
  capabilities and malformed responses stop the operation.

No service locator, event bus, repository abstraction or retry framework was
added without a concrete Phase 4 use case.

## Credential security

The production credential path uses the maintained `keyring` 4.2 ecosystem:

- Windows Credential Manager
- macOS Keychain Services
- Linux Secret Service over the user D-Bus session

There is no SQLite, JSON-file or environment-variable fallback. A locked,
missing or unsupported native store returns an error. `SecretValue` redacts
`Debug` output and zeroizes its owned string on drop. Tauri commands return only
sanitized state. The frontend token input is transient and cleared after the
save attempt.

The existing SQLite database remains ordinary, unencrypted SQLite. ADR-0010
blocks real personal messages and sensitive account metadata until a
cross-platform encryption, key wrapping, migration, backup, recovery and
deletion gate is completed.

## MAX capability and policy boundary

Supported in this phase:

- bot token authorization through the `Authorization` header
- `/me` bot validation
- authorized text sends through `/messages`
- 4,000-character MAX text limit
- typed auth, permission, network, timeout, malformed-response and rate-limit
  outcomes
- development-only long-poll update parsing for synthetic fixtures

Explicitly unsupported:

- personal-account sessions or unofficial access
- production inbound delivery from the local-only process
- webhook relay infrastructure
- listing all chats through `GET /chats`
- media, contact scraping, history and AI calls

The official API requires public HTTPS webhook delivery for production inbound
events and documents long polling for development/testing. A future optional
relay would require a new ADR, authentication/signature review and privacy
review.

## Testing and verification

Executed successfully:

- `cargo fmt --all`
- `cargo check --workspace --locked`
- `cargo test --workspace --locked` — 37 tests: MAX 5, core 8, desktop 3,
  platform 2, runtime 13, storage 6
- `bun run lint`
- `bun run typecheck`
- `git diff --check`

The test suite covers vault lifecycle/unavailability, secret redaction,
credential isolation, explicit remote target selection, missing-token failure,
production inbound denial, synthetic update normalization, cursor handling,
malformed update rejection, outbox scope mismatch and all previous Phase 1–3
regressions. No test uses a real credential, HTTP request, account or message.

Also executed successfully:

- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `bun run test` — PASS (2 tests), `bun run build` — PASS, and `bun run tauri
  build --debug` — PASS (Linux executable)
- `bun install --frozen-lockfile` — PASS (no changes)
- `RUST_BACKTRACE=full bun run tauri dev` — PASS at process-launch level after
  the startup fix; the process remained alive without the panic

Not executed or unavailable:

- Windows, macOS and Linux native credential-vault/desktop smoke tests — no
  native runners in this session
- `cargo audit`, `cargo deny`, Gitleaks, Trivy and OSV Scanner — unavailable

Unavailable scanners and native tests are not reported as passes.

## Owner-reported Linux GUI verification

The project owner manually completed the Linux GUI checklist after the startup
fix. These are owner-reported manual results, not automated test results:

- desktop window opens;
- no Tokio startup panic;
- runtime status is visible;
- system tray works;
- pause and resume work;
- emergency stop works;
- close-to-tray works;
- window restoration works;
- explicit Quit works.

The GTK warnings recorded in the incident report did not prevent the owner from
completing this checklist.

## Security review

No critical or high-severity issue is known in the implemented scope. The
review specifically checked dependency direction, secret handling, IPC return
types, native-store failure behavior, account isolation, explicit remote
targets, outbox scope binding, rate-limit mapping, malformed responses and
MAX capability denial.

Residual risks and blockers are documented rather than hidden: process-memory
exposure cannot be eliminated by `SecretValue`, Linux requires a Secret Service
session, native vault behavior needs platform runners, and ordinary SQLite is
not suitable for real personal message persistence.

## Phase 5 readiness

Phase 4 final review is complete with no critical or high-severity findings.
The branch is ready for local fast-forward merge. Production MAX inbound
delivery, real personal data and external AI remain blocked until their
separate security and policy reviews.
