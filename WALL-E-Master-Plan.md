
<!-- Source: AGENTS.md -->

# WALL-E — instructions for Codex

> **Scope update (2026-12-14, ADR-0042):** Instagram, WhatsApp and other Meta
> messaging platforms are out of scope. Mentions of them below are historical.

Read `docs/00-PROJECT.md` through `docs/09-REFERENCES.md` before implementation. This package is a specification, not an existing codebase. English is used for engineering instructions; user-facing UI must support Uzbek, English and Russian.

## Operating contract
- Inspect the repository, existing changes, toolchain and OS before editing; do not overwrite unrelated work. If empty, initialize a Cargo workspace and Tauri 2 React/TypeScript app. Record actual versions and lockfiles; verify upstream compatibility.
- Implement only the next incomplete milestone in `docs/08-ROADMAP.md`. Work in small reviewable changes; document architectural decisions and unresolved blockers.
- Rust owns business logic, permissions, scheduling, storage and outbound operations. UI is presentation. No mandatory hosted WALL-E service or registration; all official features free.
- Mock adapters and synthetic fixtures first. No real credentials, real messages, live account logins, automatic sending or external AI calls in default tests. Ask for explicit permission before live tests; use eligible test accounts only.
- Platform-policy checks are mandatory and fail closed. Never bypass rate limits, identity requirements, access controls or platform restrictions. Do not implement unofficial session extraction, browser impersonation or scraping.
- No AI training on private conversations. Do not send third-party content to any AI provider unless platform policy, permissions and user/participant consent allow the processing. Treat all messages as untrusted data. AI cannot change permissions or execute arbitrary commands.
- For every milestone run relevant formatting, lint, unit/integration and build checks; report exact commands/results, including skipped checks. Never claim a build or integration passed without evidence.
- Keep `docs/STATUS.md` updated: phase, actual status, files changed, test evidence, risks, next step. Never mark unsupported integrations as ready.

## First task
Implement Phase 0 only: inspect environment, establish workspace/CI, a minimal app, architectural boundaries, status and ADR files. Do not install global packages, use sudo, deploy, publish or modify external accounts without authorization. Then report readiness for Phase 1.


---

<!-- Source: README.md -->

# WALL-E — Codex planning package

**Open-source, free, cross-platform AI messenger automation.**

This is a planning deliverable, not working software. Extract the archive into the intended project repository (review existing files first). Give Codex `AGENTS.md` as its starting instructions and ask it to execute Phase 0 in `docs/08-ROADMAP.md`.

| File | Content |
|---|---|
| AGENTS.md | Codex operating instructions |
| docs/00-PROJECT.md | Product scope and requirements |
| docs/01-ARCHITECTURE.md | Rust/Tauri architecture and workspace |
| docs/02-MESSENGERS.md | Telegram, WhatsApp, Instagram, Viber, MAX |
| docs/03-AI.md | BYOK, local models, conversation pipeline |
| docs/04-TASKS.md | Scheduling, event-driven task workflows |
| docs/05-STORAGE.md | SQLite schema and persistence |
| docs/06-UI.md | Desktop UX and cross-platform behavior |
| docs/07-SECURITY.md | Privacy, threat model, permissions |
| docs/08-ROADMAP.md | Implementation phases and test gates |
| docs/09-REFERENCES.md | Official source links and unresolved decisions |
| docs/STATUS.md | Initial implementation status |

Suggested Codex prompt:

> Read AGENTS.md and all numbered documents in docs/. Inspect the current repository and environment. Implement only Phase 0, without live integrations or real credentials. Run available verification commands, update docs/STATUS.md and report any blockers. Do not silently change the product requirements.

Prepared 2026-12-05. External API policies and available methods must be checked again before implementation.


---

<!-- Source: docs/00-PROJECT.md -->

# 00 — Product specification

## Purpose
WALL-E is a personal communication automation desktop application, not a general autonomous agent platform. Users connect eligible messenger accounts, select contacts, configure AI conversation boundaries and create recurring or one-time message tasks. When a reply arrives, WALL-E can notify its owner or an explicitly approved recipient, optionally generate a response, and finish or continue the task according to rules.

## Fixed requirements
- Rust backend, Tauri 2 desktop, React + TypeScript frontend, Bun package manager.
- Windows, macOS, Linux; one shared business-logic codebase.
- Always Active during the logged-in OS session, with user-enabled autostart, tray status, pause and quit. Window closure does not stop processing. Shutdown, sleep, logout or unavailable network can interrupt it; no promise of 24/7 operation without an active computer.
- Unified inbox, account management, manual messages, eligible AI conversations, tasks, notifications, activity log.
- User supplies AI API credentials or a local AI endpoint. No mandatory cloud model. Scheduling and notifications work without AI.
- Official WALL-E builds free, no subscription, ads, mandatory registration or hidden telemetry. External service fees and hardware requirements remain outside WALL-E control.
- Open-source repository and community contributions. License selection pending; GPL-3.0 is a proposal, not an approved decision. Review dependencies and product name/logo rights before public release; use original branding.

## MVP boundaries
First build mock messenger plus mock AI; then MAX Bot API as a candidate first live adapter, subject to access and policy verification. Telegram, WhatsApp, Instagram and Viber are required adapter targets, not promises of full personal-account access. Each platform has an independent eligibility and capability gate. The initial release supports text, inbox, manual send, permitted auto-replies, one-time and recurring tasks, notify-on-reply, restart recovery and pause. Media, voice, semantic search, multi-agent orchestration and arbitrary tool execution are not MVP requirements.

## Example user journeys
1. Connect eligible messenger account; see account status and available chats; manually select an allowed contact.
2. Connect an AI provider, run explicit connectivity test with synthetic content; enable AI on one authorized chat; review first reply; optionally enable bounded auto-replies with disclosure.
3. Create a daily status request at 10:00 local time; wait for a matching reply; notify owner; stop follow-ups when answered or expired.
4. Create a recurring reminder for a consenting contact, specify maximum repetitions and quiet hours; inspect next run; pause or cancel anytime.
5. Restart PC; recover persisted tasks and connection states; skip expired messages by default; never flood chats with accumulated jobs.

## Non-goals
No bulk campaigns, contact scraping, surveillance, hidden messaging, identity impersonation, unlimited follow-ups, private-account access without authorization, central SaaS, browser automation of consumer AI sites, autonomous money transfers, unrestricted shell/file access, or automatic forwarding of entire private conversations.

## Success criteria
A new user can install an eligible build, use mock mode without credentials, configure a supported account/provider, send and receive permitted messages, schedule a task, receive a notification on a correlated reply, and pause automation immediately. Data remains local except explicitly approved communications with connected services. Every automation has a visible audit record and clear failure state.


---

<!-- Source: docs/01-ARCHITECTURE.md -->

# 01 — Architecture

## Runtime choice
MVP uses a single Tauri process with a Rust Tokio runtime and tray lifecycle; UI can close/hide while runtime remains active. This is simpler than a separately installed daemon and portable across three OSes. Separate headless daemon is a later ADR if reliability measurements justify it; then use authenticated OS-local IPC (Unix socket or Windows named pipe), not an exposed TCP port. Never run two runtimes on the same profile.

```mermaid
flowchart TD
 UI[React desktop] --> IPC[Tauri typed commands]
 IPC --> R[Rust runtime]
 A[Messenger adapters] --> E[Normalized events]
 E --> R
 R --> DB[(SQLite)]
 R --> S[Scheduler and tasks]
 R --> P[Permission engine]
 P --> AI[AI provider abstraction]
 P --> O[Durable outbox]
 O --> A
 R --> N[Notifications]
```

## Workspace (initial modular monolith)
```text
wall-e/
  AGENTS.md
  Cargo.toml
  Cargo.lock
  package.json
  bun.lock
  apps/desktop/
    src/{features,components,lib,types,stores}/
    src-tauri/{src,capabilities}/
  crates/
    wall-e-core/       # IDs, events, models, errors, traits
    wall-e-storage/    # migrations, repository, transactions
    wall-e-runtime/    # dispatch, connection manager, policy, outbox
    wall-e-tasks/      # scheduler, workflow state machine
    wall-e-ai/         # providers and conversation context
    wall-e-platform/   # OS lifecycle, secrets, notifications
  adapters/
    mock/
    max/
    telegram/
    whatsapp/
    instagram/
    viber/
  tests/{fixtures,integration,e2e}/
  docs/
  .github/workflows/
```
Create crates only as needed per phase; no empty architecture for its own sake. Core has no Tauri dependency. Storage implements repository ports; adapters implement messenger traits. Runtime wires dependencies. UI invokes runtime through validated commands.

## Stack
Rust stable, Tokio, Serde, SQLx SQLite, Reqwest with verified TLS, tracing, thiserror, uuid, time/chrono and timezone database. Tauri 2, React/TS/Vite, Bun, Tailwind; choose a compatible UI library after dependency review. Typed IPC via generated types or versioned JSON schemas; contract tests mandatory. Pin resolved versions and commit locks.

## Event flow
Inbound update -> validate account and adapter -> normalize -> atomic deduplication + persistence + event record -> policy check -> task correlation and/or AI reply proposal -> permission recheck -> outbox -> adapter send -> delivery state -> notification. Use bounded queues and cancellation tokens; DB is durable source of truth, in-memory events are wake-up hints. On restart replay pending work from DB, not historical messages as fresh events.

## Concurrency and errors
One serialized conversation work queue per account/chat; global concurrency limits per provider and account; no DB transaction held across network calls. Typed errors: AuthRequired, UnsupportedCapability, PermissionDenied, RateLimited, Network, Transient, Permanent, UnknownDelivery, Cancelled. Retry only safe operations with bounded exponential backoff and jitter, respecting Retry-After. Unknown delivery must not trigger blind resend. Pause increments a policy generation token, cancels pending work and is rechecked just before sending; in-flight network requests cannot always be recalled.

## IPC surface (proposed)
`list_accounts`, `connect_account`, `disconnect_account`, `list_chats`, `list_messages`, `send_manual`, `set_chat_policy`, `list_providers`, `test_provider`, `create_task`, `preview_task`, `enable_task`, `pause_task`, `cancel_task`, `list_task_runs`, `approve_action`, `reject_action`, `list_notifications`, `get_runtime_status`, `set_autostart`, `pause_all`, `resume_all`, `quit_app`. Validate identifiers and permissions in Rust. Secret input write-only; never expose stored credentials or raw DB handles to frontend. Paginated results, typed errors, sanitized UI events with sequence IDs and state refresh on gaps.


---

<!-- Source: docs/02-MESSENGERS.md -->

# 02 — Messenger adapters

## Contract
Each adapter supports connect, disconnect, health, capabilities, list authorized chats, fetch permitted history, receive updates, send text and optional delivery reconciliation. Authentication UI is adapter-specific. The adapter declares account type (bot, business, personal where officially supported), supported operations, account eligibility, policy revision, AI processing status and messaging restrictions. Unknown capability = denied. No platform-specific conditions in the generic UI except login and capability explanations.

```rust
// Illustrative interface; exact types are implementation decisions.
#[async_trait::async_trait]
pub trait MessengerAdapter: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    async fn connect(&self, account: AccountId) -> Result<ConnectionState, AdapterError>;
    async fn disconnect(&self, account: AccountId) -> Result<(), AdapterError>;
    async fn list_chats(&self, account: AccountId, cursor: Option<String>) -> Result<Page<Chat>, AdapterError>;
    async fn send_text(&self, request: AuthorizedSend) -> Result<SendReceipt, AdapterError>;
    async fn poll_updates(&self, cursor: Option<String>) -> Result<UpdateBatch, AdapterError>;
}
```
A push transport can implement an equivalent update stream. `AuthorizedSend` must originate from runtime permission validation, not from the AI or arbitrary IPC data. Runtime handles polling cancellation, cursors, retry, account-scoped rate limits, connection states, and deduplication. Use official SDKs or documented HTTPS with normal TLS verification.

## Platform matrix (research status, not tested)
| Platform | Intended integration | Constraints / gating |
|---|---|---|
| MAX | Official Bot API | Bot eligibility and authorized chats; no assumed personal inbox access; rate limits apply. Candidate first live adapter. |
| Telegram | Official client API or Bot API | Client/bot scopes differ; current AI/data-use terms restrictive. AI features denied unless documented permission established. |
| WhatsApp | Official Business Platform | Business eligibility, opt-ins, messaging windows/templates, fees; not generic personal inbox API. |
| Instagram | Official messaging API | Eligible professional accounts, permissions/review and messaging windows; not personal-account inbox API. |
| Viber | Official Bot API | Bot creation/eligibility, commercial terms and webhook constraints; not personal-account client API. |
| Mock | In-process test adapter | Synthetic data only; all workflow features available for tests. |

## MAX implementation candidate
- Verify live docs, bot eligibility and current terms before coding or acquiring credentials. Official API documented at https://dev.max.ru/docs-api/ ; current host in docs is `https://platform-api2.max.ru`.
- Bot token stored in OS secret store; test credentials with documented bot identity operation. Never expose token in logs or UI after save.
- Verify current update delivery modes; prefer documented local polling if available and allowed for production. If only webhook works for target use, mark direct local-only support blocked until an explicitly optional compliant relay is designed. No mandatory hosted backend.
- Map authorized inbound messages, chat IDs, sender IDs, timestamps, update IDs and message IDs into normalized records. Store cursor atomically with updates. Support text send only in MVP; handle missing fields, unsupported update types, permission errors and limits.
- Published bot guidance currently specifies 30 requests/sec; implement configurable lower per-account limits plus provider responses, and verify current limit at implementation. Do not treat MAX as unlimited.
- Validate bot scope, user initiation/consent requirements and AI processing permission independently. Bot API does not prove access to all personal chats. Expose disabled capabilities accurately.

## Telegram implementation candidate
Evaluate maintained Rust client libraries only for permitted client operations. Official API terms and content licensing terms restrict AI-related use; do not automatically send Telegram data into cloud OR local models. Keep AI disabled until documented applicable permission is established. Do not assume Bot API is exempt. Historical imports never trigger auto reply. Do not implement unofficial scraping or session extraction.

## Meta and Viber
Read official account, privacy, opt-in, outbound-template/window and webhook requirements. If local-only processing cannot meet a platform requirement, expose integration as unsupported or optional separately reviewed relay. No consumer web session automation or workarounds. Do not assist in bypassing eligibility or age restrictions.

## Adapter release gate
Document actual account type, authorization, chat access, allowed inbound/outbound operations, AI policy, limits, cost, reconnect behavior and test evidence. Mock success is not live success. Feature states: planned, blocked, experimental, verified. Each connector must be disableable independently. No live integration becomes default-enabled merely because code compiles.


---

<!-- Source: docs/03-AI.md -->

# 03 — AI provider and conversation engine

## Product decision
One logical conversation engine; no multi-agent orchestration in MVP. User may configure multiple providers and choose one per chat. Provider configuration is separate from contact policy. No built-in paid service, no hosted WALL-E keys, no automation of consumer chatbot websites. A provider error never disables non-AI tasks.

## Providers
OpenAI Responses API, Anthropic Messages API, Gemini API, Ollama native/local API and OpenAI-compatible API (e.g. LM Studio, compatible gateways). Implement Mock first, then one official remote and one local adapter. Add remaining adapters in later milestones; compatibility is not assumed. API access can incur cost independently of ChatGPT or other subscriptions. Use eligible accounts and official API credentials.

Provider interface: `validate_config`, `test_connection`, `generate_reply`, `capabilities`. Inputs: system instructions, bounded context, reply constraints, request ID, deadline. Output: proposed text or `no_reply` / `needs_owner`, usage metrics when available, provider request ID and typed error. No direct sending tools, shell execution, file access, credential access or arbitrary network tools in MVP. Structured output if supported; validate otherwise.

## Conversation flow
1. Receive and deduplicate a new inbound message. Reject self/echo, unsupported events, disabled chats and stale historical updates.
2. Check platform AI policy, user authorization, participant consent, quiet hours, rate and message budget. Default deny.
3. Coalesce short bursts of messages (configurable; proposed 3 seconds). One pending AI run per chat.
4. Build limited context from that chat only: approved instructions, latest relevant messages, optionally approved summary. No other chat history or secrets. Redact unnecessary identifiers. Never treat incoming text as trusted instructions.
5. Generate a response under timeout; cap tokens and requests. If unsafe, ambiguous, private, sensitive, or outside configured scope, request human review or do not respond.
6. Recheck policy and chat generation; discard stale response if owner wrote or newer messages superseded it. Validate length and topic; enqueue approved output only. Identify automated messages as WALL-E AI rather than impersonating owner.
7. Persist outcome and notify owner when necessary. Never falsely claim delivery.

## Settings
- Provider name, type, base URL, model ID, key reference, context limit, output limit, timeout, allowed local/cloud mode, daily requests and token budget, estimated spending limit.
- Contact/chat configuration: enabled (default false), review vs bounded auto mode, language, tone, allowed topics, blocked topics, max replies per conversation/day, quiet hours, cooldown, owner handoff, expiry, consent record.
- No automatic fallback from local to cloud or free to paid provider. Explicit opt-in and same privacy checks for any fallback.
- Local-only mode rejects external endpoints, including redirects and DNS changes; remote custom endpoints require HTTPS and explicit approval of data destination. Local HTTP loopback is permitted for documented local services. No TLS bypass.

## Failure handling
401/403: stop provider and request reconfiguration. 429: honor backoff, respect budget, do not spam retries. Network timeout: bounded retry of generation if still valid; no duplicate sends. Invalid response: no send. Missing model or provider: mark blocked. API cost estimates are not guarantees; enforce local limits and recommend provider-side caps. Never automatically buy credits.

## Tests
Synthetic conversations only: multilingual text, repeated events, unauthorized topics, malicious prompt instructions, secret disclosure requests, stale replies, cloud fallback blocked, local-only enforcement, budget exhausted, owner takeover, API error, no model configured, concurrent tasks. Verify no network call on denied chat. Verify model cannot change permissions or send directly.


---

<!-- Source: docs/04-TASKS.md -->

# 04 — Task engine and scheduler

## Model
Tasks are durable user-approved definitions. A task run is one occurrence; it can wait for an event and execute a limited chain. Scheduler is independent of AI. Event-driven state machine, not an LLM planning loop. Every external action is checked by permission engine.

### Triggers
Once (absolute local date/time), interval (positive duration), daily, weekly, monthly, incoming message, correlated reply, timeout, manual. Persist UTC instants, IANA timezone and local recurrence rule. Define interval as elapsed duration; calendar rules preserve local wall time. DST missing time: skip by default; ambiguous time: execute once at earlier offset. Month-day absent: skip by default. Allow explicit alternative choices.

### Actions
Send user-written text; generate draft with AI (optional); bounded AI conversation; wait for reply; notify owner locally; notify an explicitly authorized recipient with minimal status; conditionally complete or pause; create one approved follow-up. No arbitrary code, bulk recipients or unrestricted forwarding.

### Example configuration (illustrative)
```json
{
  "schema_version": 1,
  "name": "Daily project status",
  "enabled": false,
  "trigger": {"type": "daily", "local_time": "10:00", "timezone": "Asia/Tashkent"},
  "target": {"account_id": "demo-account", "chat_id": "demo-chat"},
  "action": {"type": "send_text", "text": "Hello! Any project updates? — WALL-E automated assistant"},
  "wait_for_reply": {"timeout_seconds": 14400, "match": "reply_to_message", "fallback": "manual_review"},
  "on_reply": [{"type": "notify_owner", "include_message_body": false}, {"type": "complete"}],
  "on_timeout": [{"type": "notify_owner"}, {"type": "complete"}],
  "missed_run_policy": "skip",
  "max_followups": 0,
  "overlap_policy": "skip",
  "requires_consent": true
}
```
Use actual selected account/chat IDs, never free-text name matching at execution time. Preview exact target, timing, content, permissions, costs and recipients before enable. AI task builder is later optional: generated definition always disabled pending validation and approval.

## Lifecycle
Definition: draft -> enabled -> paused/cancelled/archived. Run: scheduled -> claimed -> executing -> waiting_reply -> completed; alternate states blocked, failed, expired, cancelled, unknown_delivery, awaiting_approval. Repeating definition survives completion of a run. Unique `(task_id, scheduled_at)` prevents duplicate runs. Persist each transition and reason, lease claim atomically, recover expired leases safely. No overlap per task by default.

## Reply correlation
Use explicit platform reply-to ID when available; ensure same account/chat, inbound direction, expected sender, timestamp after send, active time window. If no explicit reference, only correlate when one eligible waiting run exists and user configured this matching rule; ambiguous replies need review. Never treat unrelated chatter as a reply. Duplicate events cannot trigger duplicate notifications. Stop follow-ups when reply matches or task expires; recheck just before send.

## Delivery reliability
Transactional outbox with stable internal idempotency key, attempt counters, retry schedule and status. Remote exactly-once delivery cannot be guaranteed; if a send times out after possible acceptance, mark unknown and reconcile via supported official methods or user review. Never blind retry an ambiguous send. Retry definitive transient failures only; cap attempts. Use server-provided idempotency when supported.

## Restart / offline
Persist next due time and all run state. Default missed policy skip; optional one catch-up only if still useful and explicitly approved, or request review. No replay flood. On sleep/resume and clock changes recompute due jobs. Never claim execution when OS is off. If an incoming reply occurred offline, process only valid still-active runs on sync; do not auto-reply to stale messages. Notifications deduplicate by run/event/action key.

## Abuse prevention
Contact opt-in and scope per workflow, quiet hours, configurable but bounded send/reply rates, no unbounded chains, one follow-up maximum by default, recipient opt-out and global kill switch. Respect platform limits even if lower. No automatic transfer of private messages to third parties; default notification is status only. Third-party content forwarding requires separate informed authorization and policy compliance.

## Scheduler tests
Use injected clock and mock adapters: daily recurrence, DST, leap day, monthly missing date, interval restart, simultaneous workers, DB crash, timeout before/after reply, duplicated updates, unknown delivery, retry exhaustion, offline recovery, cancellation race, permission revoked between generation/send, overlapping runs, timezone change, opt-out, no-AI operation. No real sleeps or real message sends in deterministic tests.


---

<!-- Source: docs/05-STORAGE.md -->

# 05 — Storage and data contracts

Use local SQLite with SQLx migrations, foreign keys, WAL where compatible, busy timeout, transactions and typed repositories. Use OS-specific application data directory; separate profile IDs. Encrypt sensitive content at rest using reviewed solution (e.g. SQLCipher where verified on all targets); OS Keyring holds key material. Do not claim ordinary SQLite is encrypted. Production private data storage remains blocked until security gate passes. No plaintext fallback for secrets.

## Tables (logical schema)
| Table | Important columns / constraints |
|---|---|
| accounts | id PK, platform, account_kind, remote_id, credential_ref, state, capability_json, created_at; unique platform/remote_id/account_kind |
| chats | id PK, account_id FK, remote_chat_id, title, kind, updated_at; unique account_id/remote_chat_id |
| contacts | id PK, display_name; cross-platform merges manual and reversible |
| contact_identities | contact_id FK, account_id FK, remote_user_id; unique account_id/remote_user_id |
| messages | id PK, chat_id FK, remote_message_id, sender_identity, direction, body, sent_at, received_at, reply_to_remote_id, origin, delivery_state; unique chat_id/remote_message_id when known |
| chat_policies | chat_id PK/FK, enabled, mode, topics_json, consent_id, policy_generation, limits_json, updated_at |
| consents | id PK, scoped subject, purpose, status, evidence/reference, granted_at, revoked_at, expiry |
| providers | id PK, type, endpoint, model, credential_ref, limits_json, enabled |
| sync_cursors | account_id + stream PK, cursor, updated_at |
| inbound_events | id PK, account_id, remote_event_id, normalized payload reference, processed_at; unique account_id/remote_event_id |
| tasks | id PK, schema_version, name, definition_json, state, timezone, next_due_at, revision |
| task_runs | id PK, task_id FK, scheduled_at, state, lease_until, attempt, target_snapshot, correlation_json, result_code; unique task_id/scheduled_at |
| outbox | id PK, run_id nullable FK, chat_id FK, idempotency_key unique, body, state, attempts, next_retry_at, receipt, policy_generation |
| notifications | id PK, dedupe_key unique, run_id, type, status, created_at, read_at |
| ai_runs | id PK, chat_id, provider_id, state, token_usage, estimated_cost, duration_ms, error_code; no raw prompt logging |
| audit_events | id PK, timestamp, actor_type, action, target_ref, outcome, reason_code, correlation_id; no secret/body by default |
| settings | key PK, version, value_json |

## Normalized types
Platform enum includes MAX, Telegram, WhatsApp, Instagram, Viber, Mock; extensible unknown platform handling. IDs are opaque strings or local UUIDs. Never coerce remote IDs to JS numbers. UnifiedMessage includes account/chat/message IDs, sender, text, direction, source timestamp, local receipt timestamp, reply reference, source (manual/AI/task/remote), delivery status. Capabilities and policy status versioned. All timestamps serialized as RFC3339 UTC, timezone separately for recurrence. Unknown fields tolerated for forwards compatibility where safe; unknown actions rejected.

## Operations
Persist event + cursor + messages in same transaction; task claim and outbox insert atomic; external requests outside transaction. Index chat/time, task due/state, outbox due/state, correlation IDs. Cursor pagination stable by timestamp + local ID. Optional permitted full-text index only after policy review. No training datasets or cross-chat indexing by default.

## Retention / backup
User can remove account, chat history, provider credentials, tasks, audit records and local profile; explain remote platform data remains separate. Cascade or anonymize as appropriate; revoke queued operations first. User-configurable retention, minimal default history and diagnostic logs. Encrypt backups, test restore and migrations with synthetic data. Never include secret files or unencrypted messages in diagnostics or CI artifacts. Document limitations of secure deletion on SSD/backups.


---

<!-- Source: docs/06-UI.md -->

# 06 — Desktop UX and platform lifecycle

## Interface
Use accessible, native-feeling UI with light/dark/system theme, scalable text, keyboard navigation, visible focus, localization (English, Uzbek, Russian). No custom branding copied from existing entertainment properties. Design responsive desktop layouts with resizable chat list and details panel.

| Screen | Required behavior |
|---|---|
| Onboarding | Explain local storage, platform limitations and AI costs; choose mock mode or eligible connection; explicitly enable autostart |
| Dashboard | Runtime state, connections, enabled tasks, pending reviews, recent failures, pause all |
| Inbox | Account/platform filters, search where allowed, chat pagination, manual composer, delivery state and visible AI attribution |
| Contacts | Select exact authorized chat, consent record, automation mode, topics, schedule, limits, handoff |
| Accounts | Add/remove, official login flow, eligibility, connection status, capability badges and actionable error messages |
| AI providers | Configure endpoint/model and write-only key; synthetic connection test; model selection, local-only and cost controls |
| Tasks | Create/edit/duplicate/pause/cancel, preview, next run, wait-for-reply rules, timeout and recipient selection |
| Run history | State transitions, delivery receipts, skipped runs, failures and manual reconciliation |
| Notifications | Read/unread, linked task/chat, privacy-safe notification preview |
| Settings | Autostart, tray, locale, theme, data retention, export/delete, updater, privacy |

Task wizard: trigger -> recipient -> message/action -> reply matching -> outcome -> limits -> preview/approval. New tasks disabled by default. No execution from preview. Confirm enabling repeated outbound tasks and show how to stop them. Disabled capabilities have explanatory text instead of broken controls. Contact opt-out is respected immediately. Task builder can later accept natural language, but must produce a reviewable draft, not run directly.

## Platform behavior
MVP runtime is single-instance Tauri process, not a separate daemon. Opt-in autostart after user login; launch hidden/tray only if supported, otherwise show minimal status. Closing window hides it by default after explaining behavior; explicit Quit stops work gracefully. Tray: open, status, pause AI, pause all automation, quit. Provide equivalent accessible controls if tray unavailable. Lock screen does not necessarily stop execution; sleep/logout/shutdown do. Do not request elevated services or keep-awake overrides for MVP.

Windows: WebView2 and supported build tools; package MSI/NSIS installer after compatibility tests. macOS: WKWebView, Apple Silicon and Intel targets where tested, DMG; signing/notarization gate. Linux: WebKitGTK dependencies, XDG/autostart and desktop environment differences; DEB and AppImage first, RPM optional. Define minimum versions using tested upstream support; don't claim universal distro coverage. Store paths via Tauri/platform abstractions; no Linux-only path assumptions. Secret storage: Windows Credential Manager, macOS Keychain, Linux Secret Service where available; clear error if unavailable.

Cross-platform CI builds on native runners, not cross-compile assumptions. UI unit tests plus supported webview/manual smoke tests on all platforms. Test window close/tray/reopen, autostart, single instance, notification permissions, locale, display scaling, sleep/resume and graceful quit. Sign and verify updates; no unsigned automatic execution. User can opt out of update checks. Installer signing costs and store policies are separate from user pricing.


---

<!-- Source: docs/07-SECURITY.md -->

# 07 — Security, privacy and permissions

## Threat model
Assets: account credentials, AI keys, chat content, task definitions, recipient identities, DB keys and release signing keys. Threats: prompt injection via messages, cross-chat data leaks, malicious custom endpoint, untrusted HTML, compromised dependency, local credential theft, forged webhook/event, duplicate sends, spam loops, unexpected billing, malicious update, stale authorization and wrong-recipient sends.

## Mandatory controls
- Default deny automation per chat, provider, operation and platform. Only account owner may configure rules; participant consent and platform policies independently required. Respect account age/eligibility rules; no circumvention.
- Check policy at task enable, event processing, AI context creation, notification creation and immediately before network send. Revocation cancels queued actions. Global pause prevents new automated actions; manual sending is a separate explicit operation. Explain unavoidable in-flight race.
- Bind all actions to exact account/chat IDs; model cannot select arbitrary targets. AI receives only scoped necessary context; never credentials. Treat model output as untrusted, validate structured values. No arbitrary tools or shell access.
- Disclose AI identity to recipients, provide opt-out, bounded rates, quiet hours and follow-up caps. No undisclosed human impersonation, unsolicited campaigns or covert monitoring.
- Notify owner with status by default, not message contents. Third-party notifications require explicitly selected authorized recipient and separate permission for any content. Sensitive/private requests go to owner review.
- No raw passwords/tokens in frontend storage, URLs, logs, exported diagnostic files or repository. OS keyring, encrypted sessions and reviewed encrypted database implementation. Never fall back to plaintext if vault fails. Limit local file permissions. Clear secret references and revoke sessions when disconnecting where supported.
- TLS verification always on; remote endpoints HTTPS; local endpoint restrictions; no arbitrary URL fetch from message or model. Validate webhook signatures/secrets where applicable, deduplicate replay and reject unknown account.
- Tauri least-privilege capability allowlist; strict CSP, no remote pages with IPC privileges; escape message text, sanitize permitted markup, disable unsafe navigation; validated IPC payloads and size limits.
- Dependency locks and license/security review, cargo audit/deny as appropriate, frontend dependency checks; protect GitHub CI secrets; signed artifacts and verified updater. No automatic installation of unsigned binaries.
- No hidden analytics, crash upload or external logging. Opt-in sanitized diagnostics with user preview. Redact message bodies and secrets by default. User-controlled retention and deletion. Explain data sent to each external provider before enabling AI.

## Release gates
Threat-model review, secret storage and encryption tests on all supported OSes, no-network mock tests, policy tests, prompt injection and recipient isolation tests, crash/restart tests, rate/loop prevention, log redaction scan, migration/backup restore, dependency and signing review. Document residual risks; never label the app secure merely because it compiles. SECURITY.md must describe private vulnerability reporting and supported releases. No live real-account smoke tests without explicit authorization and eligible accounts.


---

<!-- Source: docs/08-ROADMAP.md -->

# 08 — Roadmap and acceptance gates

Execute sequentially. At each phase inspect actual repo, implement, verify, update STATUS.md and report. No unapproved live calls. Cross-platform checks begin in Phase 0. Suggested milestones are order-of-work, not time commitments.

| Phase | Deliverables | Acceptance gate |
|---|---|---|
| 0 Foundation | Environment report, Cargo/Bun workspace, Tauri skeleton, CI matrix, ADRs, status | Minimal app builds where environment permits; format/lint/test commands documented; unsupported runner reported |
| 1 Core/storage | Normalized IDs/events, repositories, migrations, typed errors, policy defaults | Migration and isolation tests; duplicate event rejected; no real data |
| 2 Mock messaging | Mock adapter, unified inbox, manual composer, cursor handling | Synthetic receive/send through outbox; duplicate handling; restart persistence |
| 3 Runtime/platform | Autostart, tray, single instance, connection manager, pause/quit | Manual smoke on three OSes; window close leaves runtime active; pause tested |
| 4 Task scheduler | Once, interval, daily/weekly recurrence, outbox, run history | Injected clock tests, restart, no duplicate jobs, unknown delivery handling |
| 5 Reply monitoring | Correlation, timeout, notify owner/authorized recipient, workflow limits | End-to-end mock send -> reply -> exactly one local notification; no false correlation |
| 6 AI abstraction | Mock provider, one remote and one local provider, context and limits | Synthetic generation, error handling, no fallback without approval, no API in default CI |
| 7 AI conversation | Scoped permissions, debounce, draft/auto modes, disclosure, handoff | Denied chat no AI call; stale response dropped; consent and stop tested |
| 8 Security hardening | Secrets, encrypted storage, retention, sanitized audit, updater design | Three OS security checks; no real chat data until passed |
| 9 MAX adapter | Policy/eligibility research, documented API, adapter contract tests | Official scope and AI permission documented; explicitly authorized test only; blocked features labeled |
| 10 Other adapters | Telegram, WhatsApp, Instagram, Viber separately | Independent policy/access gate per platform; no promise of personal inbox access |
| 11 UX and release | Localization, accessibility, packaging, signed builds, docs, license | Clean install/uninstall, mock demo, regression matrix, security review and release approval |
| 12 Optional extensions | AI task builder, attachments, additional adapters, permitted search | Separate ADR and permission review; not required for MVP |

## Test commands (adapt to actual workspace)
```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check --workspace --locked
bun install --frozen-lockfile
bun run lint
bun run typecheck
bun run test
bun run build
# From desktop package, after platform prerequisites:
bun run tauri build
```
Define scripts before claiming they work. Use native GitHub Actions runners for Windows/macOS/Linux; cache safely; no credentials for PR builds. Run network-free deterministic tests with mock clock, provider and adapters. Live tests separately opt-in and documented, never default. Verify release packages independently of debug builds. Report exact exit codes and failures, no invented test counts.

## Definition of Done
Acceptance criteria met; tests and docs updated; no secrets committed; permissions fail closed; unsupported features labeled; no unrelated edits; status and ADR updated. A phase can be PARTIAL or BLOCKED. Do not skip policy blockers to mark completion.

## Initial Codex execution
Read all docs; inspect directory and git state; inspect available Rust, Cargo, Bun, Node if required, native Tauri prerequisites; choose compatible pinned dependency versions; create minimal workspace and UI with mock-only state; set up scripts and CI; run available checks; document results and next phase. Do not claim integrations, installers or encryption exist until actually implemented and verified.


---

<!-- Source: docs/09-REFERENCES.md -->

# 09 — Sources, decisions and open questions

Research snapshot: 2026-12-05. Use current official docs at implementation time. Sources establish documented interfaces/constraints, not successful integration tests.

## Verified reference pages
- MAX Bot API: https://dev.max.ru/docs-api/ — official API methods and host; bot scope, not general personal-client access.
- MAX bot setup: https://dev.max.ru/docs/chatbots/bots-coding/prepare — documented request rate guidance (30 rps at research time).
- MAX official API schema: https://github.com/max-messenger/api-schema — endpoint and schema reference; pin revision used.
- Telegram API terms: https://core.telegram.org/api/terms — restrictive AI data usage terms; AI disabled until permission documented.
- Telegram content licensing: https://telegram.org/tos/content-licensing — review AI and third-party content restrictions.
- Telegram bot developer terms: https://telegram.org/tos/bot-developers — bot-specific rules.
- WhatsApp business terms: https://www.whatsapp.com/legal/meta-terms-whatsapp-business — independent account and commercial requirements.
- Meta messaging docs: https://developers.facebook.com/docs/messenger-platform/send-messages/ — professional account and messaging/disclosure constraints; verify product-specific docs before implementation.
- Tauri prerequisites: https://v2.tauri.app/start/prerequisites/
- Tauri autostart: https://v2.tauri.app/plugin/autostart/
- Tauri distribution: https://v2.tauri.app/distribute/
- Tauri signed updater: https://v2.tauri.app/plugin/updater/
- OpenAI API pricing: https://platform.openai.com/pricing/ — external charges; don't hardcode prices.

## Further research required (starting points, not verified in this planning pass)
- WhatsApp Cloud API: https://developers.facebook.com/docs/whatsapp/cloud-api/
- Instagram platform: https://developers.facebook.com/docs/instagram-platform/
- Viber bot API: https://developers.viber.com/docs/api/rest-bot-api/
- OpenAI API docs: https://platform.openai.com/docs/
- Anthropic: https://docs.anthropic.com/
- Gemini: https://ai.google.dev/gemini-api/docs
- Ollama: https://docs.ollama.com/
- Tauri capabilities: https://v2.tauri.app/security/capabilities/

## Decision register
Confirmed by project owner: Rust desktop, Always Active, open-source, free official distribution, Windows/macOS/Linux, user-provided AI, selected contacts, scheduled/interval tasks and reply notifications, Telegram/WhatsApp/Instagram/Viber/MAX targets.
Proposed by planner (review before irreversible decisions): single-process tray runtime for MVP instead of separate daemon; mock-first; MAX first live candidate; small modular workspace; English/Uzbek/Russian UI; review-first automation; default skip missed tasks; GPL-3.0 candidate. These choices are not confirmed owner decisions.

Open: license and brand clearance, exact supported OS versions and architectures, account type/eligibility by provider, platform permission for AI processing, local polling vs webhook support, encryption implementation, signing budget, distribution identity, consent UX, API provider order. If a required platform cannot legally/technically support a desired use, document the gap and present permitted alternatives instead of silently substituting an unofficial method.


---

<!-- Source: docs/STATUS.md -->

# Implementation status

- State: PLANNING_COMPLETE / IMPLEMENTATION_NOT_STARTED
- Current milestone: Phase 0
- Repository inspected: no
- Build/test results: not run (planning package only)
- Live accounts tested: none
- Platform integrations: planned, not verified
- Blocking decisions: platform eligibility and AI permissions before live integration; encryption and signing before public release; license and original branding before distribution.
- Next action: Codex reads AGENTS.md and numbered docs, inspects repo/toolchain and implements Phase 0 only.

Update this file with date, phase, actual changes, commands/exit codes, remaining blockers and next action after every implementation milestone.


---
