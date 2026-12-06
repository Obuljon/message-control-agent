# ADR-0015: Verify native readiness without enabling account access

- Status: accepted for native integration verification
- Date: 2026-12-06

## Context

The official TDLib shared library can now be built from the pinned source on
Linux x86_64. The desktop needs to distinguish a missing library, a loaded
library, a verified native client, an unavailable credential vault and the
protected WALL-E database capability without suggesting that a Telegram
account is connected.

WALL-E file-backed SQLite now has an explicit SQLCipher boundary, but real
TDLib session/database files must not be created for an account until the
cross-platform storage and security review is complete.

## Alternatives

1. **Keep a static “feature gated” status** — rejected because it hides actual
   native library and client verification evidence.
2. **Authenticate during readiness** — rejected because it would require
   account credentials, access personal data and exceed this phase.
3. **Use a mock for desktop readiness** — rejected because it cannot establish
   native ABI compatibility.
4. **Run a read-only TDLib probe** — selected: load the application-controlled
   library, create a client, request `getOption(version)`, then close and
   destroy the client before reporting readiness.

## Decision

The desktop depends on the feature-gated Telegram adapter only for a typed,
non-authenticating readiness probe. In debug builds, an absolute
`WALLE_TDLIB_LIBRARY` path may be supplied for local verification; packaged
builds resolve `tdlib/<platform-library-name>` from the application resource
directory. The probe uses an application cache subdirectory, removes it after
close acknowledgement and never calls `setTdlibParameters` or an authorization
method.

The IPC response exposes separate native-library and native-client states,
TDLib version when verified, credential-vault availability, protected-storage
availability and an explicit `required`/`disabled` authorization state.
Security readiness remains
false until protected storage and owner approval pass.

Credential-vault readiness uses a read-only lookup under an ephemeral,
process-specific key. It never creates, replaces or deletes a credential. An
unavailable vault fails closed.

## Consequences

Linux x86_64 can prove the real TDLib ABI without live credentials or personal
messages. The desktop still does not register a live Telegram adapter, persist
account sessions or enable authentication. Packaging must later include the
source-built library with platform signing and loader-path controls. The
encrypted WALL-E SQLite capability is implemented, but owner review and
cross-platform evidence remain prerequisites for real private data.

## Revisit when

Revisit when TDLib is packaged and signed for every supported target and the
cross-platform encrypted-storage ADR-0010 gate has passed its migration,
reopen, incorrect-key, backup/recovery and locked-vault tests.
