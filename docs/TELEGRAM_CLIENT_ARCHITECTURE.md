# Telegram client architecture audit

- Status: `PARTIALLY_READY`
- Audit date: 2026-12-10
- Branch: `feat/telegram-auth-session-lifecycle`
- Implementation baseline: `f9fde9b` plus the current uncommitted lifecycle changes
- Scope: authentication/session-lifecycle implementation; no live authorization
  or real-message exchange was performed.

## Decision

WALL-E retains official TDLib 1.8.71 as the single Telegram runtime. The
existing Rust JSON boundary is suitable for a personal-account client and is
already feature-gated. A second MTProto runtime is not justified: it would
duplicate session ownership, authorization state handling, update supervision,
and security review. The decision is recorded in
[ADR-0023](adr/0023-telegram-runtime-tdlib-over-grammers.md) and
[ADR-0024](adr/0024-telegram-session-recovery-and-supervision.md).

TDLib's asynchronous `updateAuthorizationState` lifecycle is the source of
truth. `authorizationStateReady` is the only state that means an account is
authorized. The disposable `getOption(version)` probe only verifies that the
native TDLib client can be loaded; it does not authorize an account.

References: [TDLib getting started](https://core.telegram.org/tdlib/getting-started),
[TDLib documentation](https://core.telegram.org/tdlib/docs/), and
[Telegram QR login](https://core.telegram.org/api/qr-login).

## Existing implementation

| Boundary | Existing responsibility |
|---|---|
| `crates/wall-e-core` | Typed account, remote ID, cursor, message, credential and port types. |
| `adapters/telegram/src/lib.rs` | `TelegramTransport`, normalized account info/chats/messages, authorization and connection states, adapter capability and account-scoped validation. |
| `adapters/telegram/src/native.rs` | Feature-gated TDLib JSON FFI, `setTdlibParameters`, account session directories, QR requests, phone/code/password requests, `getMe`, connection-state observation, chat/history/search, updates and text/reply sending. |
| `apps/desktop/src-tauri/src/telegram_lifecycle.rs` | One managed native transport, idempotent account initialization, gate-aware persisted-session recovery, per-account snapshots/messages, bounded state supervisor, cancellation and graceful shutdown. |
| `apps/desktop/src-tauri/src/lib.rs` | Tauri composition, default-deny gate, typed/sanitized IPC, account-info command, repository checks, account/chat isolation and session-key access. |
| `apps/desktop/src-tauri/src/telegram/application_config.rs` | Build-time application-owned API configuration; values stay in Rust and are not returned over IPC. |
| `apps/desktop/src-tauri/src/storage.rs`, `crates/wall-e-storage` | Protected SQLCipher-backed SQLite and repository access. |
| `crates/wall-e-platform/src/credentials.rs` | OS credential-vault access for database/session keys. |
| `apps/desktop/src/App.tsx` | Presentation-only Telegram connection, QR/phone state views, cancellation, logout and transition to Chats. |
| `apps/desktop/src/lib/runtime.ts` | Typed Tauri IPC wrappers. |
| `apps/desktop/src/lib/telegramAuthorization.ts` | Pure authorization-state-to-view mapping and explanations. |

Dependency direction:

```text
React -> typed Tauri IPC -> desktop composition -> Telegram lifecycle
                                         -> TelegramTransport port
                                              -> native TDLib JSON boundary

desktop composition -> storage ports -> protected SQLite / OS credential vault
Telegram adapter -> wall-e-core and runtime ports
synthetic fixtures -> the same adapter and transport contracts
```

React does not own authorization, credentials, TDLib clients, permissions, or
message processing. Tauri commands do not expose the application hash, session
keys, authentication codes, passwords, or TDLib session contents.

## Current capabilities

The following are implemented and covered by synthetic or native-readiness
tests, but are not live-account verified:

- TDLib authorization and connection-state mapping, including phone, code, password, QR,
  email/additional-verification, registration, premium, logout, closing and
  closed states.
- Account-scoped `requestQrCodeAuthentication`; the returned link is validated,
  bounded, transient, and not logged or persisted by WALL-E.
- Account-scoped phone/code/password requests and sanitized transport errors.
- Typed `getMe` account information after `authorizationStateReady`, with
  bounded optional profile fields and no raw TDLib object exposure.
- Cancellation by closing the account-scoped TDLib client without deleting its
  vault key; logout waits for TDLib closure before removing that key.
- Protected SQLite and OS-vault gates with no plaintext fallback.
- Gate-aware restart recovery for persisted Telegram account profiles. Recovery
  obtains each account's vault key, initializes its isolated TDLib session, and
  accepts the resulting state without deleting or overwriting session files.
- A bounded Rust lifecycle supervisor observes account authorization and TDLib
  connection updates. TDLib remains responsible for network reconnect policy;
  WALL-E does not add a second connection loop or uncontrolled retry worker.
- Account, chat and recipient binding checks before chat history or sending.
- Chat discovery, search, unread counts, history, incoming update polling,
  text sending and reply contracts.
- A normal UI that keeps synthetic fixtures and diagnostics in Developer Tools.

## Missing or incomplete client capabilities

These are concrete implementation gaps, not reasons to add another runtime:

1. Binary upload/download, media transfer, contacts, richer chat metadata and
   full Telegram dialog-management operations are outside the current MVP.
2. Recovery is intentionally enabled only when the explicit debug authorization
   gate is enabled. Default startup never opens persisted personal sessions.
3. The supervisor observes bounded TDLib updates but does not persist a durable
   connection cursor or perform application-level retries; TDLib owns reconnect.
4. Real authorization, real message exchange, interactive GUI acceptance, and
   native Windows/macOS evidence are outstanding.

## Exact implementation surface for the next task

The implementation modified only the existing boundaries:

- `adapters/telegram/src/lib.rs` and `adapters/telegram/src/native.rs` now own
  normalized account info and connection-state mapping.
- `apps/desktop/src-tauri/src/telegram_lifecycle.rs` now coordinates idempotent
  initialization, gate-aware recovery and bounded observation.
- `apps/desktop/src-tauri/src/lib.rs` now exposes typed account-info IPC and
  sanitized recovery messages.
- `apps/desktop/src/lib/runtime.ts` and `apps/desktop/src/App.tsx` now consume
  connection state and display verified identity after readiness.
- Remaining implementation work is limited to media/client operations, durable
  update cursors, and approved live/native acceptance evidence.

## Security and recovery boundaries

Application-level Telegram credentials are application-owned configuration and
are supplied only inside Rust/TDLib initialization. They are not user login
fields, account-row values, IPC responses, logs, or frontend bundle inputs.
Each account has a separate vault key and TDLib session directory. Phone codes
and two-step passwords are write-only command inputs and are not persisted.
The authorization gate remains default-deny: debug build, explicit test gate,
build-time application configuration, protected storage, credential vault,
verified native TDLib, and managed runtime readiness are all required.

The current restart limitation is intentional and fail-closed: a persisted
session is not treated as authorized merely because files exist. Recovery must
reinitialize the account-scoped client and accept `authorizationStateReady`
from TDLib before exposing chats or sending.

