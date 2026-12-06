# WALL-E Phase 4 plan — secure credentials and restricted MAX adapter

Status: Phase 4 finalized in local `main`; Telegram preparation active on
`feat/phase-4-telegram-integration`.
Baseline: local `main` at `8dd676f`.

Telegram preparation is tracked in
[`docs/TELEGRAM_INTEGRATION_PLAN.md`](TELEGRAM_INTEGRATION_PLAN.md). Native
TDLib, live authentication and real personal-message persistence remain gated;
Phase 5 is not started.

## Scope

Phase 4 introduces a cross-platform credential-store port backed by native OS
credential stores, evaluates the existing SQLite sensitive-data boundary, and
adds the first documented MAX Bot API adapter where official capabilities are
sufficient. The adapter is bot-only and restricted to the operations the
official API actually supports.

No AI processing, personal-account session extraction, unofficial login,
scraping, webhook relay service, plaintext credential fallback or real test
credentials are included.

## Credential vault design

- `wall-e-core` owns the `CredentialStore` port, validated opaque keys and a
  redacted, zeroizing `SecretValue`.
- `wall-e-platform` owns the OS-backed implementation using the maintained
  `keyring` ecosystem. macOS uses Keychain Services, Windows uses Credential
  Manager and Linux uses Secret Service through the user D-Bus session.
- `MockCredentialStore` provides deterministic tests and can simulate an
  unavailable store. It is never selected as a production fallback.
- Tauri commands accept write-only credential input and return only a reference
  or sanitized status; secret values never cross frontend response boundaries.

The selected `keyring` 4.2 line is MIT/Apache-2.0, has a maintained native
store ecosystem and supports the three target backends. The project will use
its v1 API with no insecure sample/file fallback. A locked, unavailable or
unsupported store is an error and blocks account connection.

## Sensitive SQLite strategy

The current SQLite schema contains synthetic message bodies and credential
references, not credential values. Ordinary SQLite is not encrypted. Phase 4
therefore keeps real personal messages and account metadata out of the database
until an encryption gate is satisfied.

The gate must select and test a maintained encryption option on Windows, macOS
and Linux, define key wrapping/rotation, backup and restore behavior, migration
compatibility, crash recovery and deletion/retention semantics. No custom
cryptography or plaintext fallback is permitted. Until then, only synthetic
fixtures and non-sensitive metadata may be stored.

## MAX research conclusion

The official API supports bot tokens in the `Authorization` header, `GET /me`,
`POST /messages` text sends up to 4000 characters, and update normalization from
documented `Update` objects. Bot creation requires a verified organization,
individual entrepreneur or self-employed profile and moderation.

`GET /updates` long polling is limited to development/testing and is not
production-suitable. Production inbound delivery requires `POST /subscriptions`
to a public HTTPS endpoint on port 443, with trusted TLS; one endpoint cannot
serve multiple bots and polling cannot be used simultaneously. A local-only
desktop process therefore cannot provide complete production inbound support
without an optional user-operated or separately reviewed relay.

The Phase 4 adapter will implement authorized bot connection, capability
declaration, `/me` validation and authorized text sending. It will include a
strict parser for synthetic documented updates, but production inbound
transport remains explicitly disabled unless a compliant webhook boundary is
provided. Chat discovery is limited because the official `GET /chats` method is
not available; chat IDs arrive from update events/subscriptions.

## Acceptance gates

- Credential create, retrieve, replace, delete and unavailable-store tests.
- Redacted `Debug`/error behavior and no secret values in IPC or logs.
- MAX HTTP transport tests using mocked responses only.
- Invalid token, 401/403, rate-limit, timeout, malformed-response and
  cancellation tests.
- MAX text-size validation and typed supported/unsupported capabilities.
- Synthetic update normalization, duplicate-event and account isolation tests.
- Existing Phase 1/2/3 suites remain green.
- No real API smoke test without separate owner approval and an authorized test
  account.

## Explicit non-goals

No AI, personal MAX accounts, production webhook relay, media, contact scraping,
chat-list emulation, database encryption implementation, real messages or
automatic recurring sends are introduced by the initial Phase 4 slice.
