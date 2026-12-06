# ADR-0010: Sensitive SQLite storage remains gated

- Status: accepted for implementation; owner review pending
- Date: 2026-12-06

## Context

The existing SQLite schema contains message bodies and account metadata. The
Phase 4 baseline used ordinary SQLite with WAL and foreign keys, not encrypted
storage. A real credential-backed adapter therefore could not persist personal
data until the database security boundary was verified.

## Alternatives

1. Continue with ordinary SQLite and rely on filesystem permissions. Rejected
   for personal messages and sensitive account metadata.
2. Implement custom page/database encryption. Rejected as cryptographic
   overreach and unsafe without expert review.
3. Evaluate a maintained cross-platform encrypted SQLite option, then gate
   real data on tested key management, backup, migration and recovery behavior.
   Selected implementation: SQLCipher through SQLx's existing SQLite driver;
   see ADR-0016.

## Decision

Keep the current schema and repository ports. File-backed storage now has an
explicit SQLCipher boundary using a database-specific 32-byte key held by the
native credential-vault port; plaintext file connections are rejected. The
implementation has deterministic Linux encrypted persistence, wrong/missing/
locked-key, corruption, WAL/journal, transaction, backup/recovery and rotation
rollback tests. Do not persist real personal messages, tokens or sensitive
account metadata until the cross-platform native evidence and owner review are
complete. Credential values remain in the native OS vault regardless of
database encryption.

## Consequences

MAX connection validation and limited authorized sending can be developed with
mocked transport and without storing real message history. Full inbox/history
features remain blocked. Backups must not copy an unencrypted database and
must not contain keyring exports.

## Revisit when

Revisit after the selected implementation passes native compatibility,
performance, migration, restore and failure-path tests on supported platforms
and receives a separate security review. Until then the live Telegram gate
remains closed.
