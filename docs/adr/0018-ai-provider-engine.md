# ADR-0018: Messenger-independent AI provider engine

- Status: accepted for the MVP
- Date: 2026-12-06

## Context

WALL-E needs a usable AI playground without coupling provider I/O to Telegram,
another messenger adapter, or the future automation pipeline. Provider keys
must remain in the existing OS credential vault. Local and remote providers
need the same cancellation, timeout and error behavior.

## Alternatives

1. Put provider calls in the Tauri command module. Rejected because it would
   mix composition, HTTP transport, credentials and provider parsing.
2. Add a hosted WALL-E AI service. Rejected because the product is local-first
   and does not require a centralized backend.
3. Add a small provider port with concrete Mock, OpenAI-compatible and Ollama
   strategies. Selected because each implementation has a real protocol and
   the contract can be tested offline.

## Decision

`adapters/ai` owns the typed `AiProvider` contract, provider selection,
endpoint validation, HTTP response parsing, request timeout/cancellation and
sanitized provider errors. `AiProviderEngine` retrieves API keys through the
injected `CredentialStore`; it never returns them. The desktop composition
layer owns the explicit enable flag, settings IPC, active-request cancellation
slot and presentation of the standalone playground.

Remote endpoints require HTTPS. HTTP is accepted only for explicit loopback
Ollama or local-compatible endpoints. OpenAI-compatible requests use
`/chat/completions` and `/models`; Ollama uses `/api/chat` and `/api/tags`.
Mock requests are deterministic and offline.

## Consequences

- Telegram and other messenger data cannot enter the AI provider contract.
- No provider request runs unless the user explicitly enables the configured
  provider and invokes a playground or connection-test command.
- API keys are scoped by provider kind and stored only through the OS vault.
- Provider-specific features such as streaming, tools, embeddings and model
  discovery beyond connection testing are deferred.
- External providers remain subject to user cost, privacy and policy review.

## Revisit when

Conversation history, automation, streaming or structured tool calls are
approved. Those changes require new consent, context-isolation and output
validation decisions before messenger data may be considered.

## Amendment (2026-12-13)

ADR-0036 (proposed) replaces the single active-request cancellation slot
with a per-request registry and runs requests in parallel across connections.
