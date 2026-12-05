# Phase 2 implementation plan — Universal Messenger Engine

Status: authorized and in progress on `feat/phase-2-messenger-engine`.

## Scope

Phase 2 adds the transport-neutral messenger engine and a synthetic Mock
adapter. Telegram, WhatsApp, Instagram, Viber and MAX remain identifiers and
capability-gated registry entries only; no real account login, network call or
external AI call is permitted.

## Components

1. `MessengerAdapter` contract with account-scoped connect/disconnect, inbound
   polling and authorized text send.
2. Registry keyed by the core `Platform` enum with duplicate/unknown adapter
   rejection and capability lookup.
3. Explicit connection state machine with validated transitions.
4. Connection manager and supervisor owned by a Tokio runtime, bounded inbound
   queue, cancellation token and graceful shutdown.
5. Normalized incoming event flow into the Phase 1 transactional repository.
6. Outgoing flow that checks account/chat/recipient scope, capability, consent,
   policy generation and idempotent outbox intent before the adapter call.
7. Mock adapter and contract tests for all platforms, denial paths, duplicate
   events, queue saturation, cancellation, unknown delivery and shutdown.

## Quality gates

`cargo fmt`, locked workspace check, Clippy with warnings denied, workspace
tests, Bun lint/typecheck/test/build, Tauri debug build, secret scan and
available dependency checks. Native Windows/macOS evidence remains CI-only.

## Explicit non-goals

No official messenger SDK, HTTP client, credential storage, AI provider,
automatic retry of ambiguous sends, UI command expansion or Phase 3 lifecycle
features.
