# WALL-E native Telegram transport plan

- Status: active on `feat/telegram-native-transport`
- Baseline: local `main` at `d7fc597`
- Date: 2026-12-06
- Native authentication: disabled
- Live accounts/messages: prohibited in this phase

## Objective

Add an auditable native transport implementation behind the existing
`TelegramTransport` port without moving TDLib, unsafe code, filesystem details
or native handles into `wall-e-core` or `wall-e-runtime`.

The native transport may initialize an existing TDLib client and exercise the
offline protocol boundary, but the desktop application will not register it or
offer live authentication until the security, packaging and owner-approval
gates are complete.

## Official TDLib baseline

The official repository's current `master` CMake project reports TDLib
`1.8.71`. The official repository has no packaged GitHub releases, so this
project pins the reviewed source commit rather than inventing a release number:

```text
TDLIB_SOURCE_REPOSITORY=https://github.com/tdlib/td
TDLIB_SOURCE_COMMIT=d18edaa2992e9caf2968d44b5fb8bec52ebd1e66
TDLIB_VERSION=1.8.71
TDLIB_LICENSE=Boost-1.0
TDLIB_SOURCE_ARCHIVE_SHA256=9b634d610f904b7431741e59c8267b33bda6501ca7058ae2cc931c9b53976b0b
```

The commit pin must be accompanied by a verified source-archive digest before
CI downloads or builds it. No third-party binary, precompiled archive or
installation script is accepted.

## Platform and build strategy

Build TDLib from the pinned official source on native CI runners and package a
source-built shared `tdjson` library with the desktop application:

| Target | Compiler/build boundary | Status |
|---|---|---|
| Linux x86_64 | GCC/Clang, CMake, OpenSSL, zlib, gperf | Source-built and FFI-verified locally |
| Linux ARM64 | Native ARM64 runner; same source/toolchain policy | Not run |
| Windows x64 | MSVC, CMake, OpenSSL/zlib development packages | Not run |
| macOS Intel | Apple Clang, CMake, OpenSSL/zlib | Not run |
| macOS Apple Silicon | Apple Clang, CMake, OpenSSL/zlib | Not run |

The shared-library choice keeps the Rust side on the stable `td_json_client_*`
C ABI and avoids statically merging TDLib's large C++ dependency graph into the
Rust/Tauri binary. It does require explicit packaging, code-signing,
notarization and loader-path review. The loader will accept only an
application-controlled absolute path; user-provided library paths and ambient
loader search paths are rejected.

The native build must:

1. check out the exact official commit;
2. verify the source digest and license files;
3. use CMake with a C++17 compiler, OpenSSL, zlib and gperf as documented by
   TDLib;
4. build the JSON shared library without downloading binary dependencies;
5. record compiler, CMake, OpenSSL, zlib and TDLib hashes in CI artifacts;
6. package the library only on native Windows, macOS and Linux jobs; and
7. run a startup/lifecycle smoke test against the packaged artifact.

Static linking remains a documented alternative for a future release review,
but is not selected now because it increases packaging size and makes native
linker/ABI behavior harder to audit across the five target architectures.

## Implementation units and proposed commits

1. `docs(telegram): document native TDLib build strategy` — this plan and
   ADR-0014.
2. `feat(telegram): add audited tdjson FFI boundary` — feature-gated dynamic
   loader, symbol table, owned client handle, bounded JSON copy and parser
   tests. No desktop registration.
3. `feat(telegram): implement native transport lifecycle` — account-scoped
   sessions, request correlation, authorization-state mapping, update queue,
   chat listing and authorized text command mapping.
4. `feat(security): protect telegram session storage` — vault-backed keys,
   account-specific directories, restrictive permissions, deletion/recovery
   behavior and fail-closed readiness state.
5. `test(telegram): verify native lifecycle and failure handling` — injected
   fake FFI functions, malformed responses, cancellation, queue bounds,
   resource cleanup and shutdown tests.
6. `feat(desktop): expose telegram native readiness` — typed availability and
   security readiness only; live auth remains disabled.
7. `docs: record telegram native verification` — full gates, native runner
   results, startup evidence and remaining blockers.

Each unit must be independently formatted, reviewed and tested before commit.

## Dependency boundaries

```text
wall-e-core
  └── typed IDs, credentials and domain contracts
       ↑
wall-e-runtime
  └── MessengerAdapter, cancellation, permission/outbox boundaries
       ↑
wall-e-adapter-telegram
  ├── TelegramTransport port and mock transport
  └── native feature: FFI loader + TDLib JSON protocol
       ↑
wall-e-desktop
  └── composition/readiness only; no unsafe FFI or live auth policy
```

Unsafe Rust is confined to one native module. The native module owns the
library lifetime and opaque client pointer; no raw pointer or native symbol
escapes it. Tauri remains a composition layer and never owns a TDLib handle.

## Security requirements

- No API hash, session key, phone number, code, password or message content in
  logs, diagnostics, IPC responses, fixtures or commits.
- Native readiness is false when the library, source provenance, vault or
  session directory prerequisites are unavailable.
- Session directories are account-scoped, derived from validated opaque IDs,
  created with restrictive permissions where supported, and deleted only after
  TDLib close acknowledgement.
- TDLib's own encrypted database key remains in the OS credential vault.
- WALL-E's ordinary SQLite remains barred from real personal messages until the
  cross-platform encryption gate in ADR-0010 is satisfied.
- AI processing remains disabled for Telegram until platform terms, consent
  and privacy review authorize the specific use.
- Unknown delivery is never automatically resent.
- Every native request has a bounded timeout and correlation token; malformed
  or out-of-order responses fail closed.
- Native shutdown closes every client before library unload or process exit.

## Acceptance criteria

- The default workspace builds without native TDLib or a native library.
- The native feature compiles only with an explicitly configured TDLib library.
- FFI tests prove symbol loading failures, null handles, UTF-8 validation,
  pointer ownership, response-copy lifetime and exactly-once destruction.
- Transport tests prove request correlation, authorization states, bounded event
  queues, update normalization, cancellation and graceful shutdown.
- No live account authentication or real message delivery is performed.
- Linux native build and startup are verified on a real runner; Windows,
  macOS Intel and macOS ARM64 are verified on their native runners or reported
  NOT RUN.
- The Linux verification uses the real source-built `tdjson` library for client
  creation, `getOption(version)`, response parsing, close and destruction; it
  does not authenticate or initialize an account.
- Full Rust/frontend gates and unavailable security scanners are recorded
  accurately in `docs/STATUS.md`.

## Current blockers

- Windows/macOS/ARM64 native runners and signed packaging remain unavailable.
- Cross-platform encrypted WALL-E SQLite storage remains unimplemented.
- Live authentication requires separate owner approval after the above gates.
