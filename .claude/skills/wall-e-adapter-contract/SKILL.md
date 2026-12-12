---
name: wall-e-adapter-contract
description: Use whenever a WALL-E messenger adapter (MAX, Telegram, WhatsApp, Instagram, Viber, mock) is implemented or modified — the MessengerAdapter trait contract, capability rules, and the rule that AuthorizedSend only comes from runtime permission checks.
---

# WALL-E messenger adapter contract

Source: `WALL-E-Master-Plan.md` §02, checked against
`crates/wall-e-runtime/src/adapter.rs`. Platform matrix and release gate:
[reference.md](reference.md).

## The trait (as implemented)

```rust
// crates/wall-e-runtime/src/adapter.rs
pub trait MessengerAdapter: Send + Sync {
    fn platform(&self) -> Platform;
    fn capabilities(&self) -> AdapterCapabilities; // receive_updates, send_text, list_chats
    async fn connect(&self, account_id: &AccountId) -> Result<ConnectionState, AdapterError>;
    async fn disconnect(&self, account_id: &AccountId) -> Result<(), AdapterError>;
    async fn poll_updates(&self, account_id: &AccountId, cursor: Option<&Cursor>)
        -> Result<Vec<IncomingUpdate>, AdapterError>;
    async fn send_text(&self, request: &AuthorizedSend) -> Result<SendReceipt, AdapterError>;
}
```
The plan's `list_chats` is a **capability flag only**; there is no trait method
yet. Adding one changes a public contract → ADR + update every adapter + mock.

## Rules

1. **Unknown capability = denied.** Start from `AdapterCapabilities::denied()`
   and enable only what is officially supported and tested.
2. **`AuthorizedSend` originates only from runtime permission validation**
   (`ChatPolicy::authorize` → `send_authorized` in `wall-e-runtime/src/outbound.rs`).
   Adapters never build one outside `#[cfg(test)]`. AI output and IPC payloads
   never become an `AuthorizedSend` directly. Its fields are `pub`, so the
   compiler won't stop you — review must.
3. `send_text` sends to `request.remote_target` for `request.account_id` only;
   never re-resolve or substitute a recipient.
4. Return `SendReceipt::UnknownDelivery` / `AdapterError::UnknownDelivery` when
   the outcome is unknown. The runtime must never blindly resend.
5. Map platform failures to typed `AdapterError` (`AuthRequired`,
   `RateLimited { retry_after_seconds }`, `PermissionDenied`, `Network`,
   `InvalidResponse`, …). No secrets in error strings.
6. `poll_updates` returns normalized `IncomingUpdate`s with the cursor; the
   runtime persists event + message + cursor atomically and deduplicates.
   Adapters don't own retry, rate limiting, cursor persistence or dedup.
7. Official SDKs / documented HTTPS with normal TLS only. No scraping,
   session extraction or unofficial clients. Historical imports never trigger
   auto-reply. Telegram data never goes to AI.
8. No platform-specific branches in generic UI except login and capability
   explanations.

## Required tests (synthetic, offline)
Capability declaration; connect/disconnect transitions; normalization of
fixture payloads incl. missing fields and unsupported update types; error
mapping incl. rate limit + Retry-After; cross-account/chat rejection; denied
capability makes no network call. Live tests are opt-in and never default.

Also run `wall-e-security-gate` for any new adapter.
