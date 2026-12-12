---
name: wall-e-security-gate
description: Run before writing or reviewing WALL-E code that touches credentials/secrets, AI provider calls, outbound network requests, or a new messenger adapter — a fail-closed checklist that must pass before such work is called done.
---

# WALL-E security gate

Source: `WALL-E-Master-Plan.md` §07 and `docs/SECURITY.md`. Full control text,
threat model and release gates: [controls.md](controls.md).

Walk every applicable item. An item you cannot verify is **FAIL**, not "probably
fine". Report the checklist result (PASS / FAIL / N/A per item) in your reply
and in `docs/STATUS.md`.

## Checklist

**Automation and permissions**
- [ ] Default deny per chat, provider, operation and platform; unknown
      capability or missing policy = denied (`ChatPolicy::default_denied`).
- [ ] Policy rechecked at enable, event processing, AI context creation,
      notification creation **and immediately before network send**.
- [ ] Revocation / global pause cancels queued work; manual send stays a
      separate explicit operation.
- [ ] Every action bound to exact `AccountId`/`ChatId`/recipient; scope
      mismatch rejected (see `send_authorized` in `wall-e-runtime/src/outbound.rs`).
      Model output and IPC payloads cannot choose targets.

**Credentials and data exposure**
- [ ] No raw passwords, tokens, API keys or session data in frontend state,
      URLs, logs, `Debug` output, diagnostics, test fixtures, commits or CI.
- [ ] Secrets live in the OS credential vault (`wall-e-platform`); vault
      unavailable → fail closed. Never fall back to plaintext files or SQLite.
- [ ] Encrypted DB via SQLCipher through the injected vault port; no silent
      plaintext conversion.
- [ ] Notifications carry status, not message content, by default.

**AI**
- [ ] AI receives only scoped, necessary context — never credentials.
- [ ] Model output treated as untrusted; structured values validated; no tool,
      shell or URL-fetch ability.
- [ ] Telegram data never reaches any AI (cloud or local) until platform
      permission is documented.
- [ ] No external AI call in default tests.

**Network**
- [ ] TLS verification always on; no `danger_accept_invalid_certs` or similar.
- [ ] Remote endpoints HTTPS; no arbitrary URL fetch from message/model content.
- [ ] Webhook signatures validated, replays deduplicated, unknown accounts
      rejected. Rate limits and Retry-After respected.

**New messenger adapter**
- [ ] Official API/SDK only — no scraping, session extraction, impersonation or
      eligibility bypass.
- [ ] Platform policy and AI permission documented before live code; also run
      the `wall-e-adapter-contract` skill.
- [ ] Independently disableable; not default-enabled because it compiles.

**Desktop surface (if IPC/UI touched)**
- [ ] Tauri capability allowlist minimal; strict CSP; message text escaped;
      IPC payloads validated with size limits.

## Verify, don't assume
Grep the diff for `token`, `secret`, `password`, `api_key`, `session`,
`println!`, `dbg!`, `tracing::` near secrets, and `danger_`. Prove denied paths
make no network call with a test. Deeper review: `.agents/skills/walle-review-security-ci`.
