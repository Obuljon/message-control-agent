# WALL-E Phase 3 implementation report

Date: 2026-12-06
Branch: `feat/phase-3-background-runtime`
Status: final review passed; ready for local fast-forward merge

## Phase 2 finalization

Phase 2 was reviewed through the requested latest commit `8421271` and the
follow-up commits `882bf97` and `c3a2c5f`. `wall-e-runtime/src/lib.rs` was
split into focused adapter, connection, outbound and supervisor modules. The
review found no critical or high-severity issues. Rust gates, frontend gates
and the Linux Tauri debug build passed. Local `main` was fast-forwarded from
`821cd35` to `c3a2c5f`; history was preserved and nothing was pushed remotely.

## Implementation summary

Phase 3 keeps the existing single Tauri process and gives Rust ownership of the
desktop lifecycle. `LifecycleController` models running, paused,
emergency-stopped, shutting-down, stopped and failed states. `BackgroundRuntime`
owns a Tokio cancellation token and join handle. Tauri composes official
single-instance, autostart, notification and window-state plugins and the
built-in tray. React renders state and invokes narrow commands only.

No real messenger account, external AI provider, credential, session, network
client or automatic send was added.

The final review added a fail-closed guard that prevents generic settings IPC
from desynchronizing the persisted autostart flag from the OS launcher. Failed
settings persistence rolls back the in-memory change and attempts to restore
the launcher state. Runtime status now projects the live owned background-task
health, and frontend Tauri calls are centralized behind typed helpers.

## Runtime architecture and dependency graph

```text
React/TypeScript presentation
          │ typed Tauri commands
          ▼
Tauri composition root + OS plugins + tray
          │ owns AppRuntime and settings file
          ▼
wall-e-runtime: RuntimeService → LifecycleController
          │                    └→ BackgroundRuntime (CancellationToken + JoinHandle)
          ├── Phase 2 adapter/connection/supervisor ports
          └── wall-e-core: RuntimeStatus and domain contracts
          ▲
wall-e-storage → wall-e-core (unchanged Phase 1 boundary)
```

The dependency direction points inward. Core has no Tauri, SQLx, adapter or AI
dependency. Tauri owns composition, not business authorization. The frontend
does not receive raw handles, paths, credentials or database access.

## Applied patterns

- State machine: explicit `RuntimeState` values and guarded pause/resume/
  emergency-stop transitions prevent implicit lifecycle states.
- Ports and adapters: `RuntimeService` and core contracts remain independent of
  Tauri; the desktop crate adapts commands and OS facilities.
- Structured concurrency: the background task has a cancellation token and an
  owned join handle; shutdown cancels and awaits it.
- Single-instance: the maintained Tauri plugin prevents duplicate supervisors
  and focuses the existing window.
- Transactional/atomic replacement: settings write to a temporary file and then
  replace the application-data record; settings contain no secrets.
- Mock-first testing: lifecycle and runtime behavior use synthetic state and
  deterministic tests; no live service is contacted.

These patterns are used for concrete ownership and failure behavior. No service
locator, generic repository, event bus or separate daemon was introduced.

## Changed files and responsibilities

| File | Responsibility |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Rust 1.94 MSRV and locked desktop plugin dependencies |
| `apps/desktop/src-tauri/Cargo.toml` | Tauri tray/autostart/notification/single-instance/window-state dependencies |
| `apps/desktop/src-tauri/src/lib.rs` | Tauri composition, managed runtime, settings persistence, tray and typed commands |
| `apps/desktop/src-tauri/capabilities/default.json` | Minimal core capability description |
| `crates/wall-e-runtime/src/lifecycle.rs` | Lifecycle state, settings and guarded transitions |
| `crates/wall-e-runtime/src/background.rs` | Owned cancellable background task and health counters |
| `crates/wall-e-runtime/src/lib.rs` | Focused runtime module exports and service façade |
| `crates/wall-e-core/src/lib.rs` | Shared runtime status contract |
| `crates/wall-e-storage/src/repositories.rs` | Clippy-clean account-scope guards; behavior unchanged |
| `apps/desktop/src/App.tsx` | Minimal runtime settings and pause/kill controls |
| `apps/desktop/src/components/StatusCard.tsx` | Runtime state and health presentation |
| `apps/desktop/src/lib/status.ts` | Frontend status/settings types and safe fallback |
| `docs/PHASE_3_PLAN.md` | Approved Phase 3 scope and acceptance tests |
| `docs/adr/0008-phase-3-desktop-runtime.md` | Single-process lifecycle decision |
| `docs/ARCHITECTURE_AUDIT.md` | Final Phase 2 and Phase 3 review evidence |
| `docs/STATUS.md` | Current status, gates, blockers and readiness |
| `AGENTS.md` | Current milestone and implementation boundaries |

## Behavior and safety

Autostart is explicitly opt-in, disabled by default and launched hidden with a
`--autostart` marker. A second launch focuses the existing window. Closing the
window hides it when close-to-tray is enabled; explicit quit exits after
cancellation and join. The window-state plugin restores geometry through Tauri.

Pause changes the lifecycle to `Paused` and persists `automation_paused`, so a
restart restores the safe paused state. Resume is explicit. Emergency stop
latches the current process in `EmergencyStopped`; reset returns to `Paused`.
No future send path can use this phase's runtime state without rechecking the
state at its command boundary. Notifications use fixed status-only text and
respect the persisted notification preference.

## Verification results

- `cargo fmt --all -- --check`: PASS
- `cargo check --workspace --locked`: PASS
- `cargo test --workspace --locked`: PASS — core 6, desktop 2, runtime 10,
  storage 6
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASS
- `bun install --frozen-lockfile`: PASS, no changes
- `bun run lint`: PASS
- `bun run typecheck`: PASS
- `bun run test`: PASS — 2 tests
- `bun run build`: PASS
- `bun run tauri build --debug`: PASS — Linux debug executable
- Native Windows/macOS execution: NOT RUN
- `cargo audit`, `cargo deny`, Gitleaks, Trivy and OSV Scanner: NOT AVAILABLE

The earlier disk-space failure was investigated. A repository-scoped Cargo
cleanup removed 13.1 GiB of generated artifacts; no unrelated project files,
caches or user data were removed. The procedure is documented in `STATUS.md`.

## Security review

No critical or high-severity issue remains in this local scope. The frontend
cannot authorize recipients, access credentials, execute arbitrary commands or
select arbitrary paths. Persisted data excludes secrets, sessions and message
content. Default-deny policy, composite isolation, transactional event writes,
idempotency and ambiguous-delivery handling remain covered by prior phases.

This is not release security approval. Native lifecycle smoke tests, keyring and
encryption, dependency advisory scanning, signing, packaging and real-platform
policy reviews remain open.

## Git history and working tree

Phase 2 finalization was fast-forwarded into local `main` at `c3a2c5f`. Phase 3
was recorded as these atomic Conventional Commits:

- `241e9c5` — `feat(runtime): add lifecycle and cancellable background host`
- `d7855b4` — `fix(storage): simplify isolation guards`
- `06ca2a5` — `feat(desktop): add Always Active lifecycle shell`
- `3434a1b` — `docs: finalize Phase 3 review`
- `0b2ee35` — `fix(desktop): harden runtime control boundary`

The branch is ready for a local fast-forward merge. Nothing was pushed
remotely.

## Phase 4 readiness

Ready for owner review. Phase 4 can add injected-clock scheduling, durable task
and run recovery, duplicate-run prevention and missed-run policy after this
branch is reviewed and native smoke coverage is planned. It must preserve the
Rust-owned lifecycle, pause/kill-switch checks, permission rechecks and outbox
boundaries.
