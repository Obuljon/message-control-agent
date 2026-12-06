# WALL-E encrypted storage plan

- Status: active on `feat/encrypted-storage`
- Baseline: reviewed native Telegram foundation at `801723a`
- Date: 2026-12-06
- Live Telegram authentication: disabled
- Real personal messages: prohibited

## Decision under evaluation

WALL-E will retain SQLx 0.8.6 and its repository ports while linking the
SQLite driver through `libsqlite3-sys` 0.30.1's bundled SQLCipher build. The
selected Cargo feature is `bundled-sqlcipher-vendored-openssl`. SQLx already
orders the SQLCipher `key` pragma before other connection pragmas, so the
existing repository and migration architecture remains unchanged.

The implementation must prove the actual linked codec at runtime with
`PRAGMA cipher_version`, create a key before a new database exists, and refuse
file-backed plaintext connections. In-memory SQLite remains available only for
synthetic tests.

References: [SQLCipher API](https://www.zetetic.net/sqlcipher/sqlcipher-api/),
[SQLCipher design and WAL behavior](https://www.zetetic.net/sqlcipher/design/),
[SQLCipher source](https://github.com/sqlcipher/sqlcipher),
[SQLx SQLite options](https://docs.rs/sqlx/0.8.6/sqlx/sqlite/struct.SqliteConnectOptions.html),
and the [libsqlite3-sys SQLCipher feature documentation](https://docs.rs/libsqlite3-sys/0.30.1/libsqlite3_sys/).

## Scope

1. Use an injected `CredentialStore` for database-specific 256-bit keys.
2. Generate keys with the operating system random source and zeroize temporary
   byte buffers.
3. Store keys only in the existing native credential-vault port.
4. Apply the key before migrations, verify SQLCipher, then run the existing
   migrations and foreign-key/WAL configuration.
5. Reject missing, locked, wrong, corrupted and plaintext databases without
   conversion or deletion.
6. Provide explicit key rotation, encrypted backup, recovery and key removal
   operations with fail-closed errors.
7. Keep `wall-e-core` independent of SQLx, SQLCipher and filesystem details.
8. Expose capability readiness through the existing typed desktop status while
   keeping authorization disabled.

## Migration policy

Existing development databases are never silently converted. An existing file
without its vault key returns `MissingDatabaseKey`; an existing plaintext file
does not get overwritten. A future explicitly authorized migration may use a
quiesced, encrypted export workflow, but this phase does not read or convert
real databases.

Schema migrations continue to use the existing checked-in SQLx migrations and
run only after the encrypted connection has been keyed and verified. Migration
failure leaves the database and vault key in place for retry; no automatic
delete or replacement occurs.

## Backup and recovery policy

Backups are encrypted file copies after a WAL truncate checkpoint, written to a
temporary sibling, fsynced and atomically renamed to a destination that must
not already exist. The backup uses the same vault-held database key and is
recoverable only through the same key lifecycle. Plaintext export and key
export are not provided. Lost keys are unrecoverable by design.

Key rotation uses a single-connection pool. SQLCipher rekeys first, then the
vault is updated; if the vault update fails, the old database key is restored
before the error is returned. A failed rollback is a hard `KeyRotation`
failure requiring operator recovery, not an automatic retry.

## Verification matrix

- Linux x86_64: actual SQLCipher/OpenSSL build and encrypted on-disk tests.
- Windows x64, macOS Intel, macOS Apple Silicon, Linux ARM64: native builds,
  vault behavior, packaging and GUI checks remain required before release.
- Synthetic fixtures only; no credentials, personal messages or account data.
- Plaintext inspection covers the database, WAL and rollback-journal filenames.
- Security scanners remain separate gates and are reported as NOT RUN when
  unavailable.
