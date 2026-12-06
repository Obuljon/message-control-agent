# WALL-E Telegram integration plan

- Status: active on `feat/phase-4-telegram-integration`
- Baseline: local `main` at `8dd676f`
- Date: 2026-12-06
- Primary integration: authorized Telegram user accounts through official
  TDLib
- Secondary integration: existing restricted MAX Bot API adapter

## Research conclusion

Telegram officially exposes three relevant choices: the Bot API, the Telegram
API/MTProto and TDLib. The Bot API is an HTTP interface for bot accounts and
cannot provide the personal-account chat/history surface required by WALL-E.
The Telegram API and TDLib are the official route for a customized client and
user authorization.

The Telegram API Terms require an application-owned `api_id`, transparent
disclosure that the app uses Telegram, privacy protection and user knowledge
and consent for actions performed on their behalf. The terms also prohibit
using Telegram data to train, fine-tune or deploy AI/ML systems. WALL-E
therefore keeps external AI disabled for Telegram and requires explicit
permission immediately before every outbound operation.

TDLib is officially cross-platform, asynchronous, encrypted with a
user-provided database key, and exposes user authorization as an explicit
`updateAuthorizationState` state machine. It supports chat discovery, history,
incoming updates and `sendMessage`.

## Library comparison

| Option | Account scope | Cross-platform | Rust status | Security/licensing | Decision |
|---|---|---|---|---|---|
| Official TDLib | Personal and bot accounts | Windows, macOS, Linux and more | Official C/JSON interface; Rust FFI is feasible | Boost Software License; encrypted local database; official source | Selected |
| `paper-plane-developers/tdlib-rs` | TDLib account scope | Depends on TDLib | Maintained-looking wrapper, but README targets TDLib 1.8.19 and has limited activity | MIT/Apache-2.0 wrapper, TDLib license still applies | Not a direct dependency |
| `FedericoBruzzone/tdlib-rs` | TDLib account scope | Prebuilt platform artifacts | More current wrapper, but third-party binaries/releases | Requires supply-chain and binary provenance review | Rejected for core |
| Grammers | Personal and bot accounts through MTProto | Rust-native portability | Upstream repository archived on 2026-02-10 | MIT/Apache-2.0; no longer maintained upstream | Rejected |
| Raw MTProto | Personal and bot accounts | Custom implementation burden | No selected maintained Rust client | Highest protocol/security maintenance risk | Rejected |
| Official Bot API | Bot accounts only | HTTPS | Easy Rust HTTP integration | Official, simple, but cannot meet personal-account scope | Secondary only |

## Selected architecture

Use the official TDLib JSON C interface behind a WALL-E-owned Rust adapter
boundary. The first implementation slice contains the universal
`MessengerAdapter` implementation, typed transport contracts, session-key
lookups, authorization-state mapping and mock transport tests. It does not
link native TDLib or authenticate a live account.

The future native transport must:

1. pin an auditable official TDLib source revision;
2. build TDLib from source on Windows, macOS and Linux through a documented
   CMake/toolchain path;
3. use `td_json_client_*` through a small Rust FFI layer rather than adding a
   stale or unreviewed prebuilt wrapper;
4. store TDLib database encryption keys and API hashes only in the native OS
   credential vault;
5. keep TDLib database directories outside WALL-E's ordinary SQLite database;
6. complete a separate sensitive-data and packaging review before real
   messages or live authentication are enabled.

## Current implementation boundary

This branch implements:

- Telegram adapter contracts and capability declaration;
- typed authorization states;
- secure credential-key derivation for API hash and TDLib session key;
- normalized synthetic incoming updates and opaque cursors;
- authorized text sends with explicit `RemoteTarget`;
- typed auth, flood-wait, network, invalid-response and unknown-delivery
  errors;
- transport operations that remain cancellable through the runtime supervisor's
  owned futures; native implementations must use bounded operations and honor
  cancellation by future drop;
- deterministic mock transport and adapter contract tests.

This branch does not implement:

- native TDLib compilation or FFI;
- live account authentication, phone numbers, login codes or 2FA;
- production personal messages or message history persistence;
- external AI processing;
- unauthorized private-conversation access or scraping.

## Acceptance gates

- Synthetic adapter tests pass without network or credentials.
- Missing credentials and unavailable vault fail closed.
- Authorization states cannot be treated as connected until `Ready`.
- Flood waits expose a typed retry duration and are not blindly retried.
- Ambiguous sends return `UnknownDelivery`.
- Account, chat and recipient scopes remain bound before dispatch.
- TDLib session keys are never returned through IPC or logs.
- Full Rust/frontend quality gates remain green.
- Real desktop startup smoke testing is repeated because the adapter changes
  desktop composition only when native TDLib is later enabled.

## Official references

- [Telegram APIs](https://core.telegram.org/api)
- [Telegram API Terms](https://core.telegram.org/api/terms)
- [TDLib documentation](https://core.telegram.org/tdlib/docs/)
- [TDLib getting started and authorization](https://core.telegram.org/tdlib/getting-started)
- [Telegram Bot API](https://core.telegram.org/bots/api)
- [Official TDLib source](https://github.com/tdlib/td)
- [Rust TDLib wrapper reviewed](https://github.com/paper-plane-developers/tdlib-rs)
- [Archived Grammers repository](https://github.com/Lonami/grammers)
