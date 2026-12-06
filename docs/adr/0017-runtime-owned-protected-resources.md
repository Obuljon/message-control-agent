# ADR-0017: Keep protected storage and native transport in the Tauri runtime

- Status: accepted for Linux MVP implementation
- Date: 2026-12-06

## Context

The encrypted database and native TDLib transport were previously exposed as
readiness probes only. The MVP needs observable application state without
starting live account authentication or adding a second daemon.

## Decision

The existing Tauri process owns one cancellable protected-storage task and one
cancellable Telegram transport task. Storage opens the application database
through `OsCredentialStore`, runs migrations and keeps the pool alive until
graceful shutdown. The Telegram task waits for storage readiness, verifies the
application-controlled TDLib library with the non-authenticating version probe,
then holds the transport ready for separately approved authorization testing.
No phone, code, password, message polling or send operation starts during
MVP startup.

## Consequences

The UI reports actual runtime preparation state rather than an independent
capability probe. Credential-vault or database failure blocks Telegram and
never downgrades to plaintext. Both tasks have explicit ownership, cancellation
and shutdown ordering. The Linux desktop remains dependent on a running Secret
Service provider; Windows and macOS behavior still requires native verification.
