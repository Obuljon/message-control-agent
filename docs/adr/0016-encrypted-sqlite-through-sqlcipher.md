# ADR-0016: Keep SQLx and use bundled SQLCipher for encrypted SQLite

- Status: accepted for implementation on `feat/encrypted-storage`
- Date: 2026-12-06

## Context

WALL-E's existing SQLx SQLite repositories and migrations are correct for
synthetic data but ordinary SQLite does not protect message bodies, account
metadata, WAL pages or journals. The project needs a maintained, cross-platform
encrypted SQLite boundary without coupling `wall-e-core` to a database library
or duplicating repository behavior.

## Alternatives

1. **Continue with ordinary SQLite and filesystem permissions** — rejected;
   it does not satisfy the sensitive-data gate.
2. **Replace SQLx with a separate database driver** — rejected; it duplicates
   the repository boundary and creates unnecessary migration and transaction
   risk.
3. **Use a separate encryption layer around SQLite files** — rejected;
   custom page encryption would be cryptographic overreach and would not safely
   cover WAL, journals, recovery or SQLite locking.
4. **Use a maintained SQLCipher build through SQLx's existing SQLite driver** —
   selected. `sqlx-sqlite` 0.8.6 already supports ordered SQLCipher pragmas,
   and `libsqlite3-sys` 0.30.1 provides a bundled SQLCipher build with
   vendored OpenSSL.

## Decision

Keep SQLx, `SqliteRepositories`, the current migrations and all domain ports.
Enable `libsqlite3-sys/bundled-sqlcipher-vendored-openssl` through the storage
crate and expose an explicit `connect_encrypted` boundary. File-backed
`SqliteStore::connect` refuses plaintext operation. Synthetic in-memory tests
remain available through `connect_in_memory`.

The database key is 32 random bytes encoded only for SQLCipher's raw-key
pragma and stored as a `SecretValue` under a database-specific
`CredentialKey`. The key is retrieved before opening an existing file, supplied
before migrations, and never returned through IPC or logs. Missing or locked
vault access fails closed.

The connection pool is limited to one connection so key rotation can be
serialized with SQLCipher `PRAGMA rekey`. Rotation updates the vault only after
rekey succeeds and attempts to restore the old key if vault replacement fails.
Backups checkpoint and truncate WAL, copy the already-encrypted database to a
temporary sibling, fsync it and atomically rename it without overwriting an
existing destination.

## Consequences

The repository architecture and SQLx transaction semantics are preserved. The
Linux build has verified actual SQLCipher linkage and encrypted on-disk
behavior. The vendored OpenSSL build increases build time and artifact size;
native Windows, macOS and ARM64 packaging, signing and vault tests remain
unverified. Plaintext development databases require an explicit future
migration process and are not auto-converted.

SQLCipher and its bundled dependencies have permissive open-source licensing;
the exact notices must be included in future packaged distributions. The
implementation does not claim protection against a live-process memory reader,
compromised OS credential vault, leaked backups, or endpoint malware.

## Revisit when

Revisit after native builds and packaging pass on Windows, macOS Intel, macOS
Apple Silicon, Linux x86_64 and Linux ARM64, and after an owner-approved review
of migration, backup, recovery, rotation interruption and vault-lock behavior.
