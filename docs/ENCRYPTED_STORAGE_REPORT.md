# WALL-E encrypted storage report

- Date: 2026-12-06
- Branch: `feat/encrypted-storage`
- Native foundation baseline: `801723a`
- Live Telegram authentication: disabled
- Real credentials and personal messages: not used
- Status: implementation complete for owner review; not merged to local `main`

## Outcome

The storage boundary now uses SQLCipher through SQLx's existing SQLite driver.
`wall-e-core` and the repository ports remain independent of SQLx, SQLCipher,
filesystem details and operating-system credential APIs. File-backed plaintext
connections fail with `EncryptionRequired`; only the explicit encrypted entry
point can open a persistent database. In-memory storage remains available for
synthetic tests.

The database key is generated from the operating-system random source, held as
a redacted and zeroizing `SecretValue`, and stored only through the injected
`CredentialStore`. Existing files require the vault key. Missing, unavailable,
wrong or removed keys fail closed. No plaintext conversion or key export is
provided.

## Implementation

- `SqliteStore::connect_encrypted` validates the path, loads or creates a
  database-specific vault key, applies SQLCipher's raw-key pragma before
  migrations, verifies `cipher_version`, runs checked-in SQLx migrations, and
  performs an integrity check.
- The pool is limited to one connection so key rotation is serialized.
- Rotation rekeys the database before replacing the vault value. If vault
  replacement fails, the old database key is restored; rollback failure is a
  hard error requiring operator recovery.
- Backups checkpoint and truncate WAL, copy the already-encrypted database to
  a sibling temporary file, fsync it, and atomically rename it without
  overwriting an existing destination.
- Desktop Telegram readiness reports protected-storage capability only when
  the OS credential-vault probe and an ephemeral SQLCipher probe both pass.
  Authorization remains disabled and no account session is created.

## Verification evidence

The focused encrypted-storage suite passed 9 tests, including:

- real SQLCipher version and encrypted create/reopen (`4.5.7 community` on
  the current Linux build);
- missing, locked and wrong-key fail-closed behavior;
- no implicit plaintext conversion;
- successful key rotation and encrypted backup recovery;
- vault-replacement failure with rollback to the original key;
- corrupted database rejection;
- encrypted repository transaction rollback/no partial write;
- no synthetic message body in the database, WAL or rollback-journal files;
- explicit key removal preserving the file while blocking reopen.

The complete command matrix and actual results are maintained in
`docs/STATUS.md` after the final gate run. Native Windows/macOS/ARM64 tests,
credential-vault behavior and packaged distribution licensing review remain
open release gates. No unavailable scanner or native test is represented as a
pass.

## Security review

The implementation does not log or return keys, stores no credentials in the
database, and does not silently downgrade to plaintext. SQLCipher protects the
database pages and WAL/journal data at rest, but this does not protect against
a compromised running process, a compromised operating-system vault, leaked
backups, endpoint malware or an attacker with the unlocked key.

The selected bundled SQLCipher/OpenSSL dependency requires license notices in
future distributions. Cross-platform packaging, native vault behavior,
migration/backup compatibility and owner security review are still required
before enabling live Telegram authentication or personal-message persistence.
