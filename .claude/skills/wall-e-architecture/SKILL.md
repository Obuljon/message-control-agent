---
name: wall-e-architecture
description: Use whenever new Rust code is added to WALL-E or an existing module/crate is restructured — decides which crate code belongs in, which dependencies are allowed, and how events flow from adapter to outbox. Background knowledge; not a command.
user-invocable: false
---

# WALL-E architecture boundaries

Source: `WALL-E-Master-Plan.md` §01, checked against the live workspace.
Full layout, event flow and error taxonomy: [reference.md](reference.md).

## Where code goes (actual workspace)

| Crate | Owns | May depend on |
|---|---|---|
| `crates/wall-e-core` | IDs, value objects, events, models, policy, ports (repository traits, `Clock`), typed errors | serde, thiserror, time, zeroize, async-trait only |
| `crates/wall-e-storage` | SQLx/SQLCipher migrations, repository impls of core ports | core |
| `crates/wall-e-runtime` | `MessengerAdapter` trait, `AuthorizedSend`, outbound send path, connection manager, scheduler, supervisor, lifecycle | core |
| `crates/wall-e-platform` | OS keyring / credential vault, OS lifecycle services | core |
| `adapters/{max,telegram}` | messenger adapters implementing `MessengerAdapter` | core, runtime |
| `adapters/ai` | AI provider abstraction | core |
| `apps/desktop/src-tauri` | Tauri shell: wiring, typed IPC commands, tray | everything above |

The master plan's `wall-e-tasks` and `wall-e-ai` crates do **not** exist:
scheduling lives in `wall-e-runtime`, AI lives in `adapters/ai`. Create a new
crate only when a phase needs it (ADR in `docs/adr/` for a new crate).

## Hard rules

1. `wall-e-core` has **no Tauri, Tokio, SQLx, reqwest or OS dependency**. Check
   `crates/wall-e-core/Cargo.toml` before adding any dependency.
2. Storage implements core ports; adapters implement the runtime trait; the
   Tauri app wires them. Never import an adapter or storage crate from core.
3. Rust owns business logic, permissions, scheduling, storage and sends.
   React/TS is presentation only and reaches Rust through validated typed IPC.
4. The DB is the durable source of truth; in-memory events are wake-up hints.
   No DB transaction is held across a network call.
5. One serialized work queue per account/chat; bounded queues; cancellation
   tokens; restart replays pending DB work, never history as fresh events.
6. Inject clocks, IDs, repositories, adapters, providers and OS services.

## Before finishing

- New dependency edge? Confirm it matches the table above.
- Desktop init / lifecycle / IPC / background-runtime touched? A real app
  startup smoke test is mandatory (see `wall-e-test-gate`).
- Material boundary change → ADR. Deeper design guidance:
  `.agents/skills/walle-rust-tauri-architecture`, `docs/DESIGN_PATTERNS.md`.
