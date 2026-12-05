# ADR-0009: Native credential vault boundary

- Status: accepted for Phase 4
- Date: 2026-12-06

## Context

MAX bot tokens and future provider credentials must not be stored in SQLite,
frontend state, logs or plaintext files. WALL-E supports Windows, macOS and
Linux and must fail closed when a secure store is unavailable.

## Alternatives

1. Store credentials in SQLite or a JSON settings file. Rejected because both
   are plaintext persistence without an approved encryption/key-management gate.
2. Implement platform APIs separately in Tauri commands. Rejected because it
   duplicates policy and prevents deterministic testing.
3. Use a narrow core port with a platform adapter backed by native OS stores.

## Decision

Define `CredentialStore` in `wall-e-core` with typed opaque keys and a
zeroizing, redacted `SecretValue`. Implement it in `wall-e-platform` using the
maintained `keyring` ecosystem: macOS Keychain Services, Windows Credential
Manager and Linux Secret Service. Use a mock store only in tests. Do not enable
the keyring sample/file stores and do not fall back when the native store is
locked, missing or unsupported.

Create, retrieve, replace and delete are explicit operations. Tauri exposes
write-only secret input and sanitized references/status only.

## Consequences

The design is portable and keeps credentials out of the database, but Linux
requires an active Secret Service/D-Bus session and native OS smoke tests are
needed. Store-unavailable errors block account connection. Secret bytes are
still present briefly in process memory; zeroizing wrappers reduce lifetime but
do not claim protection from a compromised process.

## Revisit when

Revisit for sandboxed packaging, enterprise credential policy, mobile targets,
or a requirement for multiple explicitly selectable stores. Any plaintext or
encrypted-file fallback requires a new security ADR and owner approval.
