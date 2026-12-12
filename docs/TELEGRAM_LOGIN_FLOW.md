# Telegram login flow audit

- Status: `PARTIALLY_READY`
- Audit date: 2026-12-10
- This document describes the implemented contracts; it does not enable or
  perform live login.

## State machine

```text
closed/disconnected
        |
        v
  initialize TDLib
        |
        +--> wait_phone_number --submit phone--> wait_code
        |                                      |
        |                                      +--> ready
        |                                      +--> wait_password --submit 2FA--> ready
        |
        +--> wait_other_device_confirmation --QR approval--> ready

Any state -> closing/closed on cancellation.
Any supported state -> failed on a sanitized protocol or authorization error.
wait_email_address, wait_email_code, wait_registration and
wait_premium_purchase remain explicit unsupported/additional-verification
states; the client does not guess or claim success.
```

The backend sets `ready` only after TDLib reports
`authorizationStateReady`. A successful request, a QR link, a valid local
session directory, or the native readiness probe is not sufficient.

## TDLib mapping

| TDLib state | Rust state | UI behavior |
|---|---|---|
| `authorizationStateWaitTdlibParameters` | `wait_tdlib_parameters` | Loading/preparation. |
| `authorizationStateWaitEncryptionKey` | `wait_encryption_key` | Loading; fail closed if the current key contract is rejected. |
| `authorizationStateWaitPhoneNumber` | `wait_phone_number` | Phone entry or QR request option. |
| `authorizationStateWaitCode` | `wait_code` | Code entry; code is never persisted or logged. |
| `authorizationStateWaitPassword` | `wait_password` | 2FA password entry; password is write-only. |
| `authorizationStateWaitOtherDeviceConfirmation` | `wait_other_device_confirmation` | Render the validated transient QR link. |
| `authorizationStateWaitEmailAddress` / `WaitEmailCode` | additional verification | Explain that this MVP does not collect the value. |
| `authorizationStateWaitRegistration` / `WaitPremiumPurchase` | unsupported | Explain and stop rather than bypassing Telegram requirements. |
| `authorizationStateReady` | `ready` | Enable account-scoped client operations and Chats. |
| `authorizationStateLoggingOut` / `Closing` | transitional | Disable operations and show progress. |
| `authorizationStateClosed` | `closed` | Cancelled/disconnected; do not show chats. |

Unknown native states map to `failed`, which is safer than treating them as
authorized.

## Existing IPC contracts

The proposed logical operations map to the current commands as follows:

| Logical operation | Existing command | Notes |
|---|---|---|
| Get auth state | `get_telegram_authorization_status(account_id)` | Returns account ID, typed state, optional transient QR link and sanitized message. |
| Connection state | Included as `connection_state` in authorization status/account summaries | Observed from TDLib; TDLib owns network reconnect behavior. |
| Start login | `start_telegram_authorization(account_id)` | Creates/initializes the account-scoped TDLib client; phone input is separate. |
| Request QR | `request_telegram_qr(account_id)` | Calls TDLib `requestQrCodeAuthentication`; refresh is a new request. |
| Submit phone | `submit_telegram_phone(account_id, phone_number)` | Validates shape in Rust; input is not persisted. |
| Submit code | `submit_telegram_code(account_id, code)` | Validates shape; input is not persisted. |
| Submit 2FA | `submit_telegram_password(account_id, password)` | Uses the vault/secret boundary; input is not returned. |
| Cancel | `cancel_telegram_authorization(account_id)` | Closes only that account-scoped TDLib client and preserves resumable local session material. |
| Account info | `get_telegram_account_info(account_id)` | Calls TDLib `getMe` only after backend authorization is `Ready`; returns normalized identity fields. |
| Logout | `logout_telegram_account(account_id)` | Uses TDLib `logOut`, then removes the account session key after closure. |

All commands re-check the default-deny gate and account scope. The frontend
polls `get_telegram_authorization_status`; it does not create or infer states.

The Rust lifecycle also runs a bounded account-state supervisor. It observes
TDLib updates through the existing transport queue, records authorization and
connection state, and stops through the lifecycle cancellation token. It does
not create a second network client or retry TDLib operations independently.

## Failure and cancellation behavior

Transport errors are mapped to user-safe messages such as invalid response,
timeout, rate limit, authorization required, unsupported state, or native
unavailability. Authentication codes, passwords, QR links, API credentials,
session keys and raw TDLib payloads must not enter logs or audit events.

Cancellation is not logout. It closes the managed client while retaining the
account-scoped vault key and TDLib files for an explicit future resume. Logout
is destructive for the local session key and must be explicit. Account removal
also removes the protected local account record after the client is closed.

## Frontend responsibilities

`TelegramAuthorizationFlow` presents QR and phone methods, loading, code,
password, confirmation, additional-verification, error, cancellation and ready
views. It identifies WALL-E as a third-party client. Developer Tools contains
synthetic fixtures and diagnostics; the normal login page does not expose API
configuration or mock controls.

The UI may disable actions while the gate is unavailable, but the Rust command
must enforce the same gate. A connected UI state is displayed only after the
backend returns `ready`.

After `ready`, the UI requests `get_telegram_account_info`. The returned
normalized identity is display-only and is not written to browser storage or
used to authorize another account.

## Local debug launch diagnosis

The previous “Authorization is unavailable” result had two independent causes:

1. `WALLE_ENABLE_TELEGRAM_AUTHORIZATION` was not set, so the default-deny gate
   correctly rejected live account authorization even though TDLib's disposable
   readiness probe succeeded.
2. The current application configuration is build-time and expects
   `WALLE_TELEGRAM_API_ID` and `WALLE_TELEGRAM_API_HASH`. The ignored repository
   `.env` contains the historical `TG_API_ID`/`TG_API_HASH` names and is not
   loaded by Rust automatically. It must not be committed or displayed.

For a separately approved local debug launch, provision freshly rotated,
application-owned values in the ignored root `.env`, then map them only in the
launch process:

```bash
set -a
. "$PWD/.env"
set +a
: "${TG_API_ID:?TG_API_ID is missing from the local .env}"
: "${TG_API_HASH:?TG_API_HASH is missing from the local .env}"
export WALLE_TELEGRAM_API_ID="$TG_API_ID"
export WALLE_TELEGRAM_API_HASH="$TG_API_HASH"
unset TG_API_ID TG_API_HASH
export WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1
bun run tauri dev
```

This is an owner-approved debug procedure only. It does not change the
default-deny behavior, release builds, or backend permission checks. The user
must enter the phone number, QR approval, code and 2FA password directly in
WALL-E; automated tests must never provide those values.

If the gate remains unavailable, inspect the redacted status fields in
Developer Tools. The backend checks debug build, explicit gate, application
configuration, protected storage, credential vault, verified TDLib client and
the managed account runtime in that order. No QR or success state is fabricated
when any check fails.

The gate variable is read at runtime by the Rust desktop process with
`std::env::var`; it is not read with `option_env!` and is not cached in the
frontend. Application API values remain build-time `option_env!` inputs. If an
old `tauri dev` process is still serving the window, restart that exact WALL-E
process tree before launching with the explicit environment. Do not terminate
unrelated processes.

Developer Tools exposes only boolean gate diagnostics (`debug`/`release`, opt-in
variable present/absent, and gate open/closed), plus sanitized prerequisite
states. The unavailable blocker is rendered once on the authorization page;
the secondary status line is hidden while the gate is closed.

## Account-loading storage failure diagnosis

The authorization start path first calls `ensure_telegram_account`, before
TDLib `getMe`. Its existing account lookup used the storage repository's
`load_account` operation. The repository previously serialized enum values by
lowercasing Rust `Debug` names. Consequently `AccountState::AuthRequired` was
stored as `authrequired`, while the reader expected the documented Serde value
`auth_required`; the conversion returned `PortError::Internal`, which the
desktop command exposed as the generic account-loading failure.

The repository now serializes enums through Serde, and legacy
`authrequired`/`boundedauto` values remain readable through explicit aliases.
The fix does not rewrite existing databases, rotate keys, delete sessions or
disable encrypted storage. Account persistence failures include only a safe
category, stage and random diagnostic ID, never row contents or secrets.

This failure was in application storage mapping, not TDLib `getMe`, the OS
credential vault, or Telegram authorization. `getMe` remains gated on
`authorizationStateReady`; its sanitized error is now surfaced instead of
being silently discarded by the frontend.

## Authorization status loading and disconnected-runtime handling

The status request is accepted only while the managed lifecycle reports
`ready_for_authorization`. It then resolves the account-scoped handle, checks
that the transport still owns that account's TDLib client, drains only bounded
TDLib updates, and returns the latest authorization and connection values.

The desktop response also exposes safe diagnostics: runtime initialized,
account client registered, supervisor state, update-observer activity and the
last initialization failure category. It never includes API credentials,
phone numbers, codes, passwords, QR links or session material in diagnostics.

The reported failure had two concrete state/presentation hazards. React
replaced every IPC error with `Authorization status could not be loaded.` and
kept the previous closed/disconnected snapshot visible. Separately, the Rust
handle could reuse a cached `Ready` snapshot after its account-scoped client
had been removed. The current path preserves the sanitized backend error,
clears the stale UI snapshot, offers a manual status retry, and forces a
missing client to `closed` rather than claiming authorization or connection.

`disconnected` is therefore only a TDLib-reported connection value for a
registered client, or the explicit closed/no-client state. It is not inferred
from the existence of the Rust runtime or the readiness probe. The readiness
probe remains disposable and cannot authorize an account.

## TDLib response classification

The native boundary distinguishes invalid JSON, a missing `@type`, a missing
authorization field, an unknown authorization state, an unknown connection
state, and a TDLib `error` object. TDLib error objects do not expose their
message or payload to the UI; known authorization, permission and rate-limit
cases keep their typed mappings, while other TDLib errors become the safe
`TELEGRAM_TDLIB_ERROR_RESPONSE` category. Unknown authorization states fail
closed instead of becoming `failed` through an implicit fallback.

The loaded Linux library is the source-built TDLib 1.8.71 artifact configured
by the existing absolute-path boundary. The non-authenticating `getOption`
readiness test succeeds against that library. It does not prove Telegram
network reachability or account authorization.

## TDLib parameter initialization ordering

`setTdlibParameters` is sent through the same account-scoped client that is
stored in the native transport registry. TDLib may first emit its initial
`authorizationStateWaitTdlibParameters` update while that request is being
processed. That update is now discarded only after the parameter request has
completed; the next real authorization update is then awaited. This prevents
the precondition from being returned as the post-initialization state.

Native initialization also reuses the existing registered session. It no
longer eagerly evaluates `create_session` on every initialization call, which
previously could replace the account's client even when one already existed.
Initialization remains serialized by the existing lifecycle lock and does not
create a second Telegram runtime.

The post-parameter wait also filters the same precondition if TDLib delivers it
after the request response, not only when it was already queued. The flow must
continue to the next actual authorization update before presenting QR or phone
controls.

## Session recovery

When the explicit debug authorization gate is enabled, the desktop lifecycle
loads persisted Telegram account profiles after protected storage and TDLib
readiness. For each account it obtains the account-specific vault key and
initializes the existing TDLib session directory. Recovery is idempotent and
does not delete or overwrite session files. Missing vault keys and failed
initialization produce sanitized recoverable account messages and do not grant
access to chats.

Default startup keeps recovery disabled with the authorization gate closed.
No personal account session is opened by ordinary application startup.

## Synthetic verification plan

Before enabling a controlled live test, add or retain deterministic tests for:

1. phone -> code -> password -> ready;
2. phone -> invalid/expired code -> sanitized error;
3. QR request -> refresh -> cancellation;
4. unsupported email/registration/premium states;
5. repeated start/cancel/logout operations for one account;
6. two accounts with isolated session keys, states and chat access;
7. restart with persisted files that remain unauthorized until TDLib confirms
   `Ready`;
8. no secret values in serialized responses, logs or test artifacts.

Implemented automated coverage includes typed `getMe` authorization gating,
optional-field parsing, connection-state mapping, and account-info IPC type
propagation. Native TDLib execution remains covered only by the existing
non-authenticating readiness test.

## Live-test prerequisites (not performed)

A separately approved test must use an eligible owner-controlled Telegram
account, application-owned credentials provisioned through the documented Rust
build configuration, a working OS credential vault and protected storage, the
pinned source-built TDLib, and an explicit debug authorization gate. The test
operator must confirm consent, privacy scope, no AI processing, no unsolicited
messages, and a rollback/logout plan before entering any phone, code or 2FA
value. Test evidence must record only sanitized states and outcomes.

The current audit does not satisfy those prerequisites and does not mark login
complete.

