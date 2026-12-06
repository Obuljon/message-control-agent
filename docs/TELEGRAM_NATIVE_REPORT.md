# WALL-E native Telegram transport report

- Status: Linux x86_64 source-built TDLib and native FFI verified; cross-platform packaging gated
- Branch: `feat/telegram-native-transport`
- Baseline: local `main` at `d7fc597`
- Date: 2026-12-06

## Foundation review and merge

The existing Telegram foundation was reviewed for SOLID boundaries, adapter
contract compliance, mock behavior, authorization transitions, account
isolation, permission/outbox integration, rate limits, unknown delivery,
secret redaction, structured concurrency, cancellation and shutdown. The full
Rust/frontend gates passed with no critical or high-severity findings. The
foundation was fast-forwarded into local `main` at `d7fc597`; nothing was
pushed remotely.

## TDLib version, provenance and build strategy

The selected official source is `tdlib/td` commit
`d18edaa2992e9caf2968d44b5fb8bec52ebd1e66`. The official current CMake project
reports TDLib `1.8.71`, and the official GitHub repository has no packaged
releases. TDLib documents C++17, CMake, OpenSSL, zlib and gperf-related build
requirements and provides the `td_json_client_*` C interface. TDLib is under
the Boost Software License 1.0. The source archive digest is
`9b634d610f904b7431741e59c8267b33bda6501ca7058ae2cc931c9b53976b0b`. See the [official TDLib documentation](https://core.telegram.org/tdlib/docs/),
[official source](https://github.com/tdlib/td), and [pinned commit](https://github.com/tdlib/td/commit/d18edaa2992e9caf2968d44b5fb8bec52ebd1e66).

The selected strategy is source-built shared `tdjson` per native target:
Linux x86_64/ARM64, Windows x64, macOS Intel and macOS Apple Silicon. No
third-party precompiled binary or installation script is used. The source
digest, compiler inputs and packaged library must be verified on native CI
runners before distribution. CMake is absent from this Linux environment, so a
real Linux x86_64 build was completed in this verification.

The Linux x86_64 build used CMake 3.22.1, gperf 3.1, GCC 11.4, OpenSSL 3.0.2,
zlib 1.2.11 and parallelism 2. The `tdjson` target completed in 2056.08
seconds with peak resident memory of 3,193,036 KiB. The generated library was
`.native/tdlib-build/libtdjson.so` (SHA-256
`c791bdd397a7e1c4872b1d94fe3034931a9a279e4edcf5191392577bb1225aeb`). The
source checkout and build directory are ignored generated artifacts and are
not committed.

The exact build commands were:

```text
git clone --depth 1 --branch master https://github.com/tdlib/td .native/tdlib-src
git -C .native/tdlib-src checkout d18edaa2992e9caf2968d44b5fb8bec52ebd1e66
cmake -S .native/tdlib-src -B .native/tdlib-build -DCMAKE_BUILD_TYPE=Release -DTD_INSTALL_STATIC_LIBRARIES=OFF -DTD_ENABLE_LTO=OFF -DTD_ENABLE_PCH=OFF
cmake --build .native/tdlib-build --target tdjson --parallel 2
```

Static linking was deferred because it increases binary size and couples the
Tauri package to the full C++ dependency graph. Shared libraries make the
stable C ABI explicit, but require code signing, notarization and loader-path
review before release.

## Rust FFI architecture

`adapters/telegram/src/native.rs` is the only unsafe module. It loads exactly
the four required symbols:

- `td_json_client_create`
- `td_json_client_send`
- `td_json_client_receive`
- `td_json_client_destroy`

Safety invariants:

- `NativeLibrary` owns the dynamic library for every copied function pointer.
- `TdJsonClient` owns one non-null opaque pointer and destroys it exactly once.
- A per-client mutex serializes native calls; no concurrent receive occurs.
- Every returned C string is copied immediately before another receive/execute.
- JSON is parsed and malformed, null or unmatched responses fail closed.
- Requests receive unique `@extra` correlation values.
- Update queues are bounded and request polling is timeout-bounded.
- Session directories are derived from hex-encoded validated account IDs, not
  user-controlled path segments.
- `NativeTdJsonTransport::shutdown()` awaits close for every account session.

The feature is opt-in (`native-tdlib`) and the desktop does not register this
transport. The existing mock transport remains the default test transport.

## Native transport behavior

The transport now provides:

- account-scoped TDLib client creation and session directories;
- `setTdlibParameters` and database-key initialization;
- current TDLib JSON-bytes encoding for `database_encryption_key`, with an
  explicit fail-closed response if TDLib requests the obsolete second-step
  encryption-key operation;
- authorization-state parsing, including encryption-key readiness;
- bounded non-blocking receive polling;
- `updateNewMessage` text normalization;
- `getChats`/`getChat` chat discovery;
- authorized `sendMessage` mapping from explicit remote targets;
- typed auth, permission, flood-wait, protocol, timeout and unavailable errors;
- account disconnect and transport-wide graceful shutdown.

No live authentication, phone number, login code, 2FA, real account or real
message was used. The native transport is not registered in Tauri.

## Real native FFI verification

The ignored integration test loaded the source-built library through the
existing Rust boundary:

```text
WALLE_TDLIB_LIBRARY="$PWD/.native/tdlib-build/libtdjson.so" \
WALLE_TDLIB_SESSION_ROOT="$PWD/.native/tdlib-session-probe" \
cargo test -p wall-e-adapter-telegram --features native-tdlib --test native_tdlib -- --ignored --nocapture
```

The test passed with one test. TDLib created a real client, returned version
`1.8.71` from `getOption(version)`, reported commit
`d18edaa2992e9caf2968d44b5fb8bec52ebd1e66`, emitted the initial
`authorizationStateWaitTdlibParameters`, then accepted `close` and destroyed
the client. No TDLib parameters, database key, account credential or message
were supplied. This verifies dynamic loading, symbol resolution, client
creation, request correlation, response copying/parsing and cleanup at the
actual ABI boundary.

The same probe was attempted once more after the final commits, but Cargo had
to rebuild dependencies after the target cleanup and the filesystem filled
before the test binary started. That rerun is recorded as blocked by disk
capacity; it does not invalidate the earlier one-test PASS, and no source code
changed between the successful probe and the documentation-only commit.

## Session protection and encrypted storage

API hashes and TDLib database keys continue to use the existing native OS
credential vault boundary. The desktop readiness command performs only a
read-only vault probe and uses a temporary cache directory for its
non-authenticating client probe. Session directories are account-scoped and
receive restrictive directory permissions where supported. TDLib's own
encrypted local database remains separate from WALL-E SQLite.

WALL-E's ordinary SQLite is not encrypted. Real personal messages and sensitive
account metadata remain blocked by ADR-0010. Key generation, wrapping,
rotation, backup/recovery, WAL/journal protection and deletion semantics for a
cross-platform encrypted WALL-E database are not implemented in this phase.
The native transport therefore reports security readiness as blocked and the
desktop connection controls remain disabled.

## Telegram policy boundary

The implementation follows Telegram's official API surface and does not use
authentication bypasses, unofficial account access, hidden automation or
unsolicited delivery. Telegram's official API terms impose restrictions on
use of platform data for AI/ML development and require application owners to
meet the applicable consent, privacy, disclosure and API-credential
requirements. WALL-E therefore keeps Telegram-originated data out of external
AI processing and training until a separate platform-policy and privacy review
approves the exact use case. References: [Telegram API terms](https://core.telegram.org/api/terms)
and [Telegram API documentation](https://core.telegram.org/api).

## Desktop and port verification

The typed desktop status now exposes:

- `official_tdlib` integration type;
- `library_unavailable`/`library_available` native transport state;
- `not_checked`/`verified`/`verification_failed` native client state;
- the verified TDLib version when available;
- read-only credential-vault availability and protected-storage state;
- `required`/`disabled` authorization state;
- `security_ready: false`;
- disabled authentication/disconnect/removal controls.

The normal `bun run tauri dev` command was blocked before application launch by
Vite reporting `listen EPERM: operation not permitted 127.0.0.1:1420`. No
owner process was visible in the current process table or `/proc/net/tcp` after
the failure, so no unrelated process was terminated. This is an environment
permission/port-binding blocker, not evidence that WALL-E occupied the port.
One initial temporary-port attempt used a relative Cargo target path and
exhausted the filesystem in a nested target directory; that generated
directory was removed and the subsequent run used an absolute target path.
A real Linux launch using temporary port 1421 then started Vite and
`.native/cargo-target/debug/wall-e-desktop`, remained alive for the bounded
run and exited only when the timeout stopped the dev process. No Tokio startup
panic occurred. GUI interaction was not available to automation in this
session, so window, tray and button behavior are not claimed as automated
passes.

## Disk management

The native build and Tauri verification use `.native/` for generated source,
build and Cargo artifacts; it is ignored and never committed. The initial
scoped Cargo cleanup removed 18.1 GiB. A later post-commit probe rebuild filled
the filesystem before the test started; `cargo clean --manifest-path
Cargo.toml --target-dir "$PWD/.native/cargo-target"` removed only that exact
generated target and recovered 12.2 GiB. No unrelated project files, user data,
databases or credentials were removed.

## Verification

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --locked --all-features --offline` | PASS |
| `cargo test --workspace --locked --all-features --offline` | PASS — 55 non-ignored tests |
| `cargo clippy --workspace --all-targets --locked --all-features --offline -- -D warnings` | PASS |
| `cargo test -p wall-e-adapter-telegram --features native-tdlib` | PASS — 18 unit tests |
| `bun install --frozen-lockfile` | PASS |
| `bun run lint` | PASS |
| `bun run typecheck` | PASS |
| `bun run test` | PASS — 2 tests |
| `bun run build` | PASS |
| `bun run tauri build --debug` | PASS — Linux debug executable with absolute target path |
| Normal Linux `bun run tauri dev` | BLOCKED — Vite received `EPERM` binding 127.0.0.1:1420 before launch |
| Temporary-port Linux startup | PASS — process launch, no Tokio panic; GUI interaction unavailable |
| Native TDLib source build | PASS — pinned official source, Linux x86_64 |
| Real native FFI integration test | PASS — 1 ignored test executed against built `libtdjson.so` |
| Final post-commit native probe rerun | BLOCKED — dependency rebuild exhausted the filesystem before test startup; generated target then cleaned |
| Windows/macOS/ARM64 native builds | NOT RUN — native runners unavailable |
| Advisory scanners | NOT AVAILABLE — not installed |

## Actual Git history

The Telegram foundation was fast-forwarded into local `main` at `d7fc597`.
Native preparation then used these atomic commits:

```text
67093fc docs(telegram): document native TDLib build strategy
2f0deec feat(telegram): add audited tdjson FFI boundary
587ace4 feat(desktop): expose Telegram native readiness
8357a55 fix(telegram): use current tdlib database key contract
8d43fa7 feat(telegram): verify source-built tdjson readiness
5bf3b66 docs(telegram): record source-built tdlib verification
8241e13 docs(telegram): record final probe limitation
853f4a0 feat(desktop): expose authorization readiness state
71346b2 docs(telegram): document authorization gate
```

The native branch remains unmerged and unpushed.

## Remaining blockers

- Install/verify CMake and native TDLib build dependencies on CI runners for
  targets other than the verified Linux x86_64 environment.
- Build and smoke-test all five target architectures natively.
- Complete signed packaging, loader-path, notarization and update review.
- Complete ADR-0010 encrypted WALL-E SQLite design and implementation.
- Perform a separate owner-approved security review before live authentication.

Phase 5 remains blocked. This branch must not be merged into `main` until owner
review is complete.
