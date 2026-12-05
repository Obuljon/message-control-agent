# Architecture audit

Status: updated after Phase 3 desktop-runtime review on 2026-12-06.

Scope: the Phase 0 desktop foundation, Phase 1 core/storage contracts, Phase 2
mock messenger engine and Phase 3 Rust-owned desktop lifecycle.

## Summary

No critical or high-severity architecture defects were found in the implemented
scope. Dependency direction remains inward and account/chat/recipient
isolation is enforced by repository checks and composite SQLite foreign keys.
The Phase 3 Linux Tauri build passed; Windows and macOS native CI remain
unverified.

The final Phase 1 review covered commits `0b15e42`, `89d8cad`, `b298b1b`,
`cd55aed` and the final regression commit `821cd35`.
The latest commit adds idempotent outbox and audit ports; regression coverage
proves duplicate enqueue is a no-op. Policy tests cover stale generations, wrong
recipients, default denial and unknown platform capabilities.

## Phase 2 review

The Phase 2 review found no critical or high-severity defects in the mock-only
engine. Adapter objects are substituted through an object-safe port; the core
remains free of runtime and adapter dependencies; account-scoped connection
state, bounded queues, cancellation propagation and exact outbound scope checks
are covered by runtime tests. Live platform policy and credential reviews are
correctly still open.

The review explicitly covered the requested latest Phase 2 commit `8421271` and
the follow-up SRP split and final review commits `882bf97` and `c3a2c5f`.

`wall-e-runtime/src/lib.rs` was reviewed for SRP and split in `882bf97` into
adapter contracts, connection/registry state, supervisor, and outbound
processing modules. The public API remains unchanged and the runtime test suite
was rerun after the split.

## Phase 3 review

The Phase 3 review found no critical or high-severity defects in the local
desktop runtime. Rust owns lifecycle state, pause/resume invariants, the
emergency-stop latch and the cancellation-owned background task. Tauri is only
the composition root for OS integration and typed command adaptation. The
single-instance plugin is registered first; the background task has an owned
join handle; close-to-tray does not terminate the process; explicit quit and
OS exit requests cancel and join the task before exit.

Settings are persisted under the platform application-data directory with an
atomic temporary-file replacement. The persisted record contains only
autostart, close-to-tray, notification preference and the paused automation
flag. Invalid or missing records fall back to safe defaults. No credentials,
sessions or message content are written by Phase 3.

The capability remains `core:default` because tray/window operations are built
into the Tauri shell and all privileged plugin operations are invoked through
Rust-owned commands. This is the minimum verified capability in the current
Tauri version; a generated per-command capability set should replace it before
shipping privileged frontend APIs.

The official Tauri plugins currently require Rust 1.94, so the workspace MSRV
was raised from 1.85 to 1.94 and the installed Rust 1.99 toolchain was checked.

The final Phase 3 regression review in `0b2ee35` found no critical or
high-severity issues. Generic settings IPC now rejects autostart drift, failed
settings writes attempt rollback, runtime status reflects the owned task's
health, and frontend calls use a typed command wrapper. Required Linux gates
passed again; native Windows/macOS smoke remains explicitly unverified.

## Findings

### PASS — dependency direction

`wall-e-core` depends only on Serde and has no Tauri, SQLx, messenger or AI SDK
dependency. `wall-e-runtime` depends on the core contract crate. The Tauri crate
depends inward on both and owns only composition and IPC. The React frontend
consumes a narrow status contract.

### PASS — responsibilities and boundaries

- `wall-e-core`: serializable, UI-independent status contract.
- `wall-e-runtime`: mock messenger engine, lifecycle state and owned background
  task boundary.
- `apps/desktop/src-tauri`: Tauri builder, managed state and command adapter.
- `apps/desktop/src`: presentation and browser-preview fallback.

There are no empty storage, adapter, AI or scheduler crates to create premature
structure.

### PASS — current SOLID and design-pattern use

The foundation uses dependency inversion through the runtime/core boundary and a
thin command adapter. It does not introduce unnecessary repositories, factories,
service locators or event buses. The existing ADR and design-pattern guidance
make Ports and Adapters, state machines and transactional outbox future choices,
not presentational ceremony.

### PASS — error and concurrency scope

The Tauri state mutex is used only for short synchronous command/event access;
no lock is held across the background task's cancellation or join await.
`BackgroundRuntime` owns its cancellation token and join handle, so Phase 3
does not create detached tasks. Network, database and live adapter work remains
outside the desktop lifecycle scope.

### PASS — Tauri IPC and capabilities

Phase 3 commands accept only typed settings or fixed control operations; they
do not expose secrets, raw handles, arbitrary paths or arbitrary outbound
targets. The capability file grants only the core default set and no shell,
filesystem, HTTP or credential plugin permissions. The CSP is explicit and
remote pages are not configured.

### PASS — cross-platform structure

The workflow uses native Ubuntu, macOS and Windows runners and does not assume
cross-compilation. The Linux build was executed locally. Native Windows/macOS
jobs and desktop lifecycle smoke tests remain unverified.

### FIXED — unnecessary direct dependencies

`serde_json`, `thiserror` and the Tauri crate's unused direct `serde` dependency
were removed from the current manifests. `thiserror` remains a documented Phase
1 choice but is not included until typed domain errors exist.

### LOW — typed IPC duplication

The frontend mirrors `RuntimeStatus` manually because Phase 0 has one command.
Before the IPC surface grows, choose generated types or a versioned schema and
add contract tests. Do not add a generator speculatively in Phase 0.

### LOW — capability narrowing follow-up

`core:default` is broader than the current command surface requires. It remains
safe for the mock-only shell because no frontend shell, filesystem, HTTP or
credential permission is granted. Replace it with generated per-command core
permissions before shipping a larger privileged frontend API.

### LOW — startup failure handling

The Tauri entry point uses `expect` for unrecoverable builder/startup failure and
the status command uses `expect` for a poisoned in-process mutex. This is
acceptable for the Phase 0 fail-fast shell but should become explicit typed error
mapping once runtime initialization and user-visible failure states exist.

### LOW — static Phase 0 values

The mock status text, development port and initial window dimensions are
intentional foundation values. Later runtime settings should be centralized and
validated rather than copied into UI code.

### LOW — generated asset scope

Tauri's icon generator produced desktop plus unused mobile/store assets. The
desktop assets referenced by `tauri.conf.json` are required; the extra generated
assets are harmless but should be pruned or intentionally retained before a
release packaging policy is finalized.

## Security review result

PASS for the Phase 0 scope, with the capability-narrowing and startup-error
follow-ups above. There are no credentials, sessions, private messages,
databases, network clients, external AI calls or automated sends in the current
foundation. This is not a release security approval; encryption, keyring,
retention, adapter policy and signed-update gates remain open.

## Required follow-up

Address the typed IPC, capability narrowing, lifecycle error handling and asset
scope during the phase where each feature is introduced. Do not implement them as
unrelated Phase 1 work.
