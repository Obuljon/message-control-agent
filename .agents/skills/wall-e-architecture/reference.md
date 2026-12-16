# WALL-E architecture reference

From `WALL-E-Master-Plan.md` §01 (planned) with the workspace as it exists.

## Runtime model
Single Tauri process with a Rust Tokio runtime and tray lifecycle. The UI can
close/hide while the runtime stays active. Never run two runtimes on the same
profile. A separate headless daemon needs an ADR and must use authenticated
OS-local IPC (Unix socket / named pipe), never an exposed TCP port.

```
UI (React) → Tauri typed commands → Rust runtime
Messenger adapters → normalized events → runtime
runtime → SQLite | scheduler/tasks | permission engine
permission engine → AI provider abstraction | durable outbox → adapter
runtime → notifications
```

## Event flow (inbound → send)
Inbound update → validate account and adapter → normalize → atomic
deduplication + persistence + event record → policy check → task correlation
and/or AI reply proposal → permission recheck → outbox → adapter send →
delivery state → notification.

## Concurrency and errors
- One serialized conversation work queue per account/chat; global concurrency
  limits per provider and account.
- Typed errors: AuthRequired, UnsupportedCapability, PermissionDenied,
  RateLimited, Network, Transient, Permanent, UnknownDelivery, Cancelled.
- Retry only safe operations, bounded exponential backoff + jitter, honour
  Retry-After. UnknownDelivery never triggers a blind resend.
- Pause increments a policy generation token, cancels pending work and is
  rechecked immediately before sending.

## Planned vs actual workspace
| Planned | Actual |
|---|---|
| wall-e-core | `crates/wall-e-core` |
| wall-e-storage | `crates/wall-e-storage` (SQLCipher via credential-vault port) |
| wall-e-runtime | `crates/wall-e-runtime` (also holds adapter trait + scheduler) |
| wall-e-tasks | not created — scheduler in `wall-e-runtime/src/scheduler.rs`, models in `wall-e-core/src/scheduler.rs` |
| wall-e-ai | not created — `adapters/ai` |
| wall-e-platform | `crates/wall-e-platform` |
| adapters/mock | mock lives in `wall-e-runtime/src/mock.rs` |
| adapters/max, telegram | present; whatsapp/instagram/viber not created |

## IPC surface (proposed)
`list_accounts`, `connect_account`, `disconnect_account`, `list_chats`,
`list_messages`, `send_manual`, `set_chat_policy`, `list_providers`,
`test_provider`, `create_task`, `preview_task`, `enable_task`, `pause_task`,
`cancel_task`, `list_task_runs`, `approve_action`, `reject_action`,
`list_notifications`, `get_runtime_status`, `set_autostart`, `pause_all`,
`resume_all`, `quit_app`.
Validate identifiers and permissions in Rust. Secret input is write-only.
Never expose stored credentials or raw DB handles. Paginated results, typed
errors, sanitized UI events with sequence IDs and refresh on gaps.

## Stack
Rust stable, Tokio, Serde, SQLx SQLite, Reqwest with verified TLS, tracing,
thiserror, uuid, time. Tauri 2, React/TS/Vite, Bun. Pin versions, commit locks.
