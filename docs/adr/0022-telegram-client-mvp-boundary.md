# ADR-0022: Telegram client MVP boundary

- Status: Accepted for the local MVP
- Date: 2026-12-07

## Context

The normal Chats page previously rendered only synthetic fixtures even though
the native TDLib transport already supported account-scoped authorization,
chat discovery, update polling and text sending. The product requires a
usable third-party Telegram client while preserving the existing default-deny
authorization gate, encrypted local storage, vault-backed session keys and
the exclusion of Telegram data from AI processing.

## Decision

Extend the existing Telegram adapter and TDLib boundary with typed chat
history, chat search, unread counts, reply-aware text sending, and explicit
photo/document/unsupported message metadata. The desktop shell exposes these
operations through narrow Tauri commands bound to an authorized account ID.
Discovered accounts, chats and messages are persisted through the existing
protected SQLite repository ports; inbound event persistence retains duplicate
prevention and account/chat foreign-key isolation.

The React Chats page consumes only real-client IPC. Synthetic Telegram data
remains in Developer Tools and tests. The current MVP supports text compose,
reply selection, history refresh, search and media/document metadata. Binary
media download/upload and rich edit operations remain disabled until a secure
platform file-selection and TDLib content contract is approved.

## Alternatives considered

1. Keep the normal Chats page synthetic-only: rejected because it does not
   satisfy the product requirement for a Telegram client.
2. Add a separate Telegram daemon: rejected because the existing Tauri-owned
   lifecycle already owns the account-scoped TDLib sessions.
3. Let React call TDLib or store chat data locally: rejected because Rust must
   own credentials, permissions, account isolation, persistence and protocol
   handling.

## Consequences

- The client remains local-first and does not require a centralized backend.
- Real account operations are still unavailable unless the existing separately
  approved debug gate, application configuration, vault, protected storage,
  and native TDLib readiness checks all pass.
- Native message content is treated as untrusted data and is never forwarded
  to the AI provider engine.
- Native platform smoke testing and approved live-account testing remain
  release prerequisites; synthetic tests do not prove live compatibility.
