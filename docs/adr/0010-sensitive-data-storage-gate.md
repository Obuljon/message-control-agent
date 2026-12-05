# ADR-0010: Sensitive SQLite storage remains gated

- Status: accepted for Phase 4
- Date: 2026-12-06

## Context

The existing SQLite schema contains message bodies and account metadata. It is
currently ordinary SQLite with WAL and foreign keys, not encrypted storage.
Phase 4 introduces a real credential-backed adapter, so storing real personal
messages before the database security boundary is verified would create an
unacceptable confidentiality gap.

## Alternatives

1. Continue with ordinary SQLite and rely on filesystem permissions. Rejected
   for personal messages and sensitive account metadata.
2. Implement custom page/database encryption. Rejected as cryptographic
   overreach and unsafe without expert review.
3. Evaluate a maintained cross-platform encrypted SQLite option, then gate
   real data on tested key management, backup, migration and recovery behavior.

## Decision

Keep the current schema for synthetic fixtures and non-sensitive references.
Do not persist real personal messages, tokens or sensitive account metadata
until an encryption implementation is selected and tested on Windows, macOS
and Linux. The future gate must define database-key generation and wrapping,
rotation, locked/unavailable behavior, backup/restore, migration compatibility,
retention/deletion and crash recovery. Credential values remain in the native
OS vault regardless of database encryption.

## Consequences

MAX connection validation and limited authorized sending can be developed with
mocked transport and without storing real message history. Full inbox/history
features remain blocked. Backups must not copy an unencrypted database and
must not contain keyring exports.

## Revisit when

Revisit after a maintained encryption option passes native compatibility,
performance, migration, restore and failure-path tests and receives a separate
security review.
