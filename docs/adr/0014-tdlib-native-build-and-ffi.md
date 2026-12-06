# ADR-0014: Build official TDLib from source behind a narrow dynamic FFI boundary

- Status: accepted for native transport preparation
- Date: 2026-12-06

## Context

The Telegram adapter foundation has a stable `TelegramTransport` port but no
native client. Official TDLib exposes the required personal-account client
surface through the asynchronous `td_json_client_*` C interface. Its current
official source tree reports version 1.8.71, while the official repository does
not publish release packages. The application must support Linux x86_64 and
ARM64, Windows x64, macOS Intel and macOS Apple Silicon without trusting
unverified third-party binaries.

The C interface has important invariants: request/response matching uses
`@extra`; `td_json_client_receive` must not be called simultaneously from two
threads; returned strings are owned by TDLib and become invalid after the next
receive/execute call; and clients must be closed before termination.

## Alternatives

1. **Unreviewed prebuilt TDLib binaries** — rejected because provenance,
   compiler inputs, updates and signing cannot be established.
2. **A third-party Rust wrapper** — rejected for the first native boundary
   because wrapper/native-version coupling and unsafe ownership remain opaque.
3. **Static link TDLib into the Tauri binary** — deferred; it increases binary
   size and platform linker/ABI coupling.
4. **Official TDLib shared `tdjson` plus direct Rust FFI** — selected.
5. **Raw MTProto or browser automation** — rejected by the existing Telegram
   transport ADR and project policy.

## Decision

Pin official TDLib commit
`d18edaa2992e9caf2968d44b5fb8bec52ebd1e66` and build it from source on native
CI runners. Package only source-built shared `tdjson` libraries. Load them from
an application-controlled absolute path through a feature-gated Rust module.

The native module will:

- own the `Library` and opaque client pointer together;
- copy every returned C string before the next TDLib call;
- serialize receive calls and correlate responses with `@extra`;
- bound update queues and request timeouts;
- validate null pointers, UTF-8, JSON shape and error objects;
- close clients before dropping the library; and
- expose only typed methods to `TelegramTransport`.

Unsafe code is confined to the native module and documented with invariants.
The feature is not enabled by default, and the desktop does not register the
native transport during this phase. No live authentication is available.

## Consequences

The project gets a small auditable C boundary and reproducible source-build
inputs, with no native dependency in `wall-e-core` or `wall-e-runtime`. Shared
library packaging, code signing, notarization, source-digest verification and
five-target native CI become release responsibilities. The current environment
cannot execute the native build because CMake is absent; this is recorded as a
blocker rather than hidden behind a fake success.

TDLib's encrypted local database remains distinct from WALL-E SQLite. API
hashes and database encryption keys remain OS-vault values. Real personal
messages remain blocked until ADR-0010's cross-platform encryption gate passes.

## Revisit when

Revisit if TDLib publishes signed release artifacts, changes its C ABI, changes
licensing/build requirements, or a maintained Rust binding provides audited
reproducible artifacts for every supported target.
