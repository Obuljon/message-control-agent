# Runtime startup incident: Tokio reactor missing

- Date: 2026-12-06
- Branch: `feat/phase-4-secure-max-integration`
- Severity: critical startup regression
- Status: fixed in working tree, pending owner review

## Symptom and reproduction

The requested Linux reproduction was executed with GUI/network permission:

```text
RUST_BACKTRACE=full bun run tauri dev
```

The process reached the Tauri launch, then exited with code 101:

```text
thread 'main' panicked at crates/wall-e-runtime/src/background.rs:35:20:
there is no reactor running, must be called from the context of a Tokio 1.x runtime
```

The full backtrace identified the call chain:

```text
tokio::task::spawn
BackgroundRuntime::start_with_interval  background.rs:35
BackgroundRuntime::start                background.rs:25
AppRuntime::new                         desktop/src-tauri/src/lib.rs:81
Tauri setup hook                        desktop/src-tauri/src/lib.rs:393
tauri::App::run
```

This is a source-confirmed Tokio-context failure, not a network, credential,
MAX or frontend failure.

## Root cause

The runtime crate's original `BackgroundRuntime::start_with_interval` called
`tokio::spawn` directly. `tokio::spawn` requires an entered Tokio runtime on
the calling thread. Tauri's synchronous `.setup` callback was calling
`AppRuntime::new`, which eagerly started the supervisor from the GTK/Tao event
loop thread without a Tokio context.

The task itself was owned and cancellable, but its creation boundary was
invalid. The existing `#[tokio::test]` covered only creation inside a valid
runtime and therefore could not expose the desktop integration failure.

## Regression introduction

`git blame` identifies `241e9c5 feat(runtime): add lifecycle and cancellable
background host` as the commit that introduced the direct `tokio::spawn` call.
`06ca2a5 feat(desktop): add Always Active lifecycle shell` introduced the Tauri
setup path that invoked it during real desktop startup. The failure was not
introduced by Phase 4 credential or MAX code.

The committed remediation is `5a3fabf fix(runtime): initialize background
supervisor within managed async context`, followed by
`cd56881 fix(runtime): reject duplicate background supervisor start`.

## Architectural fix

The runtime remains Tauri-independent. `wall-e-runtime` now exposes:

```rust
pub fn start_with_handle(
    handle: &tokio::runtime::Handle,
) -> Result<Self, BackgroundStartError>
```

and uses `handle.spawn(...)`. The desktop composition layer obtains the already
owned Tauri runtime handle:

```rust
let runtime_handle = tauri::async_runtime::handle();
let app_runtime = AppRuntime::new(settings_path, state, runtime_handle.inner())?;
```

No second Tokio runtime is created, no nested `block_on` was introduced, and no
task was detached. `AppRuntime` retains the single owned `BackgroundRuntime`
and shutdown continues to cancel and await its join handle through the Tauri
composition boundary.

Startup now has explicit readiness state. The background task sets `ready` and
`active` only after it begins executing, and clears both during cancellation.
Invalid zero intervals fail before task creation through the typed
`BackgroundStartError`.

## Regression coverage

Added tests cover:

- startup outside an existing Tokio context using an injected handle;
- startup inside a Tokio runtime;
- readiness transition after task scheduling;
- invalid startup configuration;
- cancellation and graceful join;
- repeated shutdown calls;
- the desktop application's single owned supervisor slot;
- existing lifecycle, pause, emergency-stop and shutdown behavior.

The focused suite passed with 13 `wall-e-runtime` tests and 3 desktop tests.

## Real desktop smoke evidence

After the fix, the exact command was run again:

```text
env RUST_BACKTRACE=full bun run tauri dev
```

Observed output reached:

```text
Finished `dev` profile
Running `/.../target/debug/wall-e-desktop`
```

The process remained alive for the observation window and emitted no startup
panic. The final run emitted two GTK `gtk_widget_get_scale_factor` critical
warnings in this limited desktop environment, but the process did not exit.
It was then stopped from the terminal. This verifies that the previous Tokio
startup panic is gone at process-launch level, while the GTK warnings remain a
native desktop-environment follow-up.

The GUI automation surface reported no native applications and could not
enumerate the WALL-E window. Therefore the following are **not claimed as
passed**: visible window confirmation, system tray interaction, pause/resume
clicks, emergency-stop click, close-to-tray behavior, and GUI-initiated quit.
They remain a manual/native desktop verification blocker.

## Remaining risk

Native Windows/macOS/Linux GUI lifecycle coverage remains outstanding. Future
desktop initialization, lifecycle, IPC or background-runtime changes must run a
real application startup smoke test; build success and automated tests alone
are insufficient.
