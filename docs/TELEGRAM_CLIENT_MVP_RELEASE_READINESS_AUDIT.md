# Telegram Client MVP Release Readiness Audit

Date: 2026-12-10  
Branch: `feat/telegram-client-mvp`  
HEAD: `e190fb4`  
Local `main`: `cb53c9b`

## Recommendation

**PARTIALLY_READY** for a separately controlled acceptance-test preparation.

**NOT READY** for merge, release, live account authorization, or real message
exchange. This audit performed no live Telegram authorization, did not send or
receive messages, did not enable the authorization gate, did not change
credentials, and did not rewrite Git history.

Update 2026-12-10: the application no longer reads repository-root `.env`
files. The current application-owned build provider and its
`configuration_unavailable` state are documented in
[ADR-0021](adr/0021-telegram-application-configuration.md). The historical
credential findings below remain valid.

## Git state and branch comparison

- The working tree was clean at the start of the audit.
- `main` is the merge base; the feature branch is 15 commits ahead and 0
  commits behind.
- The branch changes 40 tracked files relative to `main`, including the native
  TDLib boundary, desktop IPC, client UI, storage integration, tests and
  security documentation. This is a broad feature merge, not a small isolated
  patch.
- `git diff --check cb53c9b...e190fb4` passed.
- No merge was performed.

Merge risks are concentrated in the credential incident history, the
Linux-only native evidence, the large desktop surface, and the absence of an
approved end-to-end account test. The current authorization gate remains
default-deny, which is correct and must remain so until the owner explicitly
authorizes a test.

## Credential incident

### Finding

Commit `14fbc77` added non-empty values for the application-level Telegram
`TG_API_ID` and `TG_API_HASH` variables to the tracked `.env.example` file.
These are Telegram application credentials, not a user's phone number, login
code, password, or account session key.

The current branch contains the sanitized replacement from `94b7cc0`. The
known reachable-history hit is the `.env.example` snapshot in `14fbc77`; the
audit did not print or reproduce either value. No remote publication was
identified by this repository inspection, but local Git history still retains
the objects.

Current containment evidence:

- `.env` is untracked, ignored, mode `600`, and is not printed or returned by
  the application.
- Tracked `.env.example` contains empty placeholders only.
- `scripts/check-no-secrets.sh`: PASS.
- Current source, scanned text/log files, `target`, and desktop distribution
  output contained no matching non-placeholder assignments.
- The values' current server-side status is **unknown**. Until the owner
  revokes or replaces the application through Telegram's official application
  management surface, they must be treated as potentially active.

### Required owner-controlled remediation

1. Do not use the exposed application values for a live test.
2. In Telegram's official [API application management flow](https://my.telegram.org/auth?to=apps), open the affected application under API development tools and use the available official revoke/delete control. If Telegram does not offer an in-place hash rotation, delete and recreate the application according to the official flow.
3. Provision replacement values only through the protected build environment
   using `WALLE_TELEGRAM_API_ID` and `WALLE_TELEGRAM_API_HASH`. Keep them out
   of source, shell history, logs and issue trackers.
4. Before any history rewrite, create a restricted local Git bundle outside the
   worktree and obtain explicit owner approval.
5. After approval, use a reviewed `git filter-repo` procedure to remove the
   secret-bearing historical template from every intended local ref. Do not
   run an ad-hoc rewrite.
6. Re-run the secret guard and a non-disclosing scan over all refs, build
   artifacts and logs. Review the rewritten history before considering any
   remote publication.

The official [Telegram application creation guidance](https://core.telegram.org/api/obtaining_api_id)
confirms that `api_id` and `api_hash` are application-level values obtained
through `my.telegram.org`. The [Telegram API Terms](https://core.telegram.org/api/terms)
require application developers to protect credentials and user privacy.

No revocation was performed because the task explicitly withholds that
authorization. No history rewrite was performed.

## Authorization readiness and exact gate

The Rust gate in `apps/desktop/src-tauri/src/lib.rs:765-834` is fail-closed.
The authorization path is available only when all of the following are true:

1. The process is a debug build; release builds are rejected.
2. `WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1` is explicitly present. It is not
   enabled by ordinary startup and was not enabled during this audit.
3. The Rust process loaded valid application configuration from build-time
   provisioned `WALLE_TELEGRAM_API_ID` and `WALLE_TELEGRAM_API_HASH` values.
4. Protected encrypted storage is ready.
5. The native credential vault is available.
6. The managed TDLib runtime completed its disposable native-client
   verification and is `ReadyForAuthorization`.
7. The account-specific session can obtain or create its vault-backed TDLib
   database key.

The application configuration never crosses the frontend IPC boundary. The
gate status exposes only enum/readiness information and sanitized reasons.
Authorization commands independently repeat the explicit gate check.

TDLib `getOption(version)` readiness is only a native-library/client probe. It
does not authorize a user or make account requests available. TDLib's official
documentation states that ordinary requests are available only after
`authorizationStateReady`; this remains the acceptance criterion for a
connected account. See [TDLib getting started](https://core.telegram.org/tdlib/getting-started)
and [authorizationStateReady](https://core.telegram.org/tdlib/docs/classtd_1_1td__api_1_1authorization_state_ready.html).

## Session persistence and recovery review

The implementation uses:

- An application-data session root at the platform app-data directory plus
  `telegram/`.
- An account-specific directory derived from the opaque account ID.
- A separate OS-vault key named from the account scope for each TDLib database
  encryption key.
- TDLib `database_encryption_key` supplied only inside the Rust native boundary.
- Directory permission restriction and no plaintext fallback.

Cancel closes the account-scoped TDLib client without deleting the vault key.
Logout waits for TDLib to reach `authorizationStateClosed`, then deletes the
account's vault key. Account removal cancels the client, deletes the key and
removes the persisted account record.

The restart behavior has an important limitation: persisted TDLib files and
vault keys survive restart, but the lifecycle does not automatically initialize
every persisted account. Listing accounts rehydrates local account identifiers;
the user must explicitly start/resume an account session. This is acceptable
for a controlled test only if it is documented and manually verified. It is a
release-readiness gap for an expected automatic reconnect experience.

Required recovery test:

1. Authorize an eligible test account only after owner approval.
2. Confirm the account reaches `authorizationStateReady` and stop normally.
3. Restart with the same profile and approved gate.
4. Resume the same account without entering credentials again.
5. Confirm exactly one account-scoped TDLib client exists, no duplicate
   messages are created, and the account cannot read another account's data.
6. Cancel, logout and remove the account separately; verify key deletion and
   denial after each operation.

## QR authorization and state review

The native adapter sends TDLib `requestQrCodeAuthentication` through the
existing managed account session. It accepts only a bounded `tg://login?token=`
link from `authorizationStateWaitOtherDeviceConfirmation`; the link is transient
IPC data and is not logged, persisted, forwarded to a QR service, or exposed by
unrelated commands. Non-QR and terminal states clear it.

The existing state mapping covers phone, code, password, QR confirmation,
email, registration, premium-purchase, ready, logout, closing, closed and
failed states. Unsupported states fail closed with a sanitized explanation.
Cancellation closes the managed session; logout uses TDLib's logout operation.
The UI displays connected only after the backend reports `ready`.

QR refresh/expiry behavior still requires real manual verification. The test
must confirm that a refreshed backend link replaces the previous QR, an expired
or invalid link is not rendered as scannable, cancellation clears the flow, and
an accepted QR reaches `authorizationStateReady`. Telegram documents QR login
as an expiring token flow; see the [official QR login documentation](https://core.telegram.org/api/qr-login).

## Real acceptance-test checklist

### Preconditions

- Owner confirms the replacement application credentials are active and the
  historical incident is contained.
- Owner confirms an eligible test account, consent, Telegram API Terms review,
  and a dedicated test chat/contact.
- Linux Secret Service, protected storage, native TDLib 1.8.71 and the
  account's app-data directory are available.
- Owner explicitly approves one observed debug run. Do not use production
  accounts or personal conversations.
- Start only from a shell with the explicit debug gate; never place the gate in
  default scripts or CI.

### QR authorization

- Start WALL-E with the approved gate and a build provisioned with replacement
  application values.
- Confirm Developer Tools shows config, vault, protected storage, native TDLib
  and managed runtime ready without showing secret values.
- Open Accounts → Telegram → Connect → QR.
- Confirm the QR is backed by the current TDLib response, not a fixture or
  hardcoded token.
- Scan only from an already authorized Telegram client belonging to the owner
  of the eligible test account.
- Observe every backend state until `authorizationStateReady`; stop on any
  unexpected state or policy warning.
- Confirm account metadata and the Chats transition appear only after ready.
- Verify cancel, refresh/expiry, sanitized errors and logout.

### Session and account isolation

- Restart and resume the same account without re-entering credentials.
- Add a second eligible test account only if separately approved.
- Switch accounts and verify chat/history/send requests remain bound to the
  selected account.
- Attempt a synthetic cross-account identifier mismatch and confirm denial
  before any TDLib request.
- Remove one account and confirm its session key and local data are no longer
  usable while the other account remains isolated.

### Message exchange

- Use a dedicated test chat with explicit participants and no personal data.
- Verify initial chat list, history, search and unread count.
- Send one explicit manual text message and one reply; confirm the selected
  account and chat are displayed before sending.
- Receive one expected test reply and verify update polling/deduplication.
- Confirm no AI provider, scheduler, automation or unsolicited send is
  involved. Telegram content must remain excluded from AI processing.
- Stop immediately on wrong-recipient, duplicate-send, missing-permission or
  unknown-delivery behavior. Do not retry ambiguous sends automatically.

## Missing GUI smoke tests

The available automated environment has no supported interactive desktop
control tools (`wmctrl`/`xdotool` were unavailable). The current bounded Linux
startup invocation produced no panic, port-conflict, or secret-pattern output,
but returned exit code 1 and did not establish click-level GUI evidence. This
is not a GUI PASS.

The following manual checks remain missing:

- Window opens and remains visible after startup.
- Accounts → Telegram → Connect opens the dedicated flow.
- Gate-disabled explanation is actionable and controls remain disabled.
- QR and phone tabs switch without creating duplicate sessions.
- QR refresh, expired/invalid-link handling, cancel and sanitized error states.
- Backend-confirmed ready state opens Chats; intermediate state never does.
- Chat list, history, search, account switching, reply and manual send in the
  authorized test chat.
- Logout, account removal, window close behavior, tray behavior and graceful
  quit.
- Restart recovery with one managed TDLib client and preserved account scope.

## Cross-platform limitations

- Linux x86_64 source-built TDLib readiness has prior documented evidence; no
  live account was used.
- Windows and macOS native TDLib, Secret Service equivalents, packaging and
  GUI smoke tests remain unverified.
- The Tauri debug build is not a signed release package and does not prove
  native platform compatibility.
- Binary media transfer remains disabled; only typed metadata is represented.
- Synthetic tests prove state and isolation contracts, not Telegram server
  compatibility or account authorization.

## Verification performed for this audit

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked` | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked --quiet` | PASS — 88 passed, 2 environment/native tests ignored |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 5 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS |
| `bash scripts/check-no-secrets.sh` | PASS |
| `git diff --check cb53c9b...HEAD` | PASS |
| Linux bounded `bun run tauri dev` without authorization gate | INCOMPLETE — exit code 1; no panic, port-conflict or secret-pattern evidence; no interactive GUI evidence |
| Real Telegram authorization or message exchange | NOT RUN by policy |

## Final decision

The branch is **PARTIALLY_READY** for owner review and preparation of a
controlled Linux test. It is **not ready** to merge or call Telegram
integration verified. The immediate blockers are credential rotation/revocation
status, explicit owner approval for any history cleanup, actual Linux GUI
startup evidence, an approved real QR authorization, restart recovery, and
real test-chat message exchange. Windows/macOS verification remains a separate
release limitation.
