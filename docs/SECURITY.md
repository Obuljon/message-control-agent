# Security and privacy standard

Status: required project standard, prepared during Phase -1 on 2026-12-06.

WALL-E is local-first, but it handles credentials, private conversations,
recipient identities, task definitions and potentially paid AI providers. The
application is not considered secure because it compiles; security is a release
gate with evidence on supported operating systems.

## Assets and threats

Assets include messenger credentials and sessions, AI API keys, local database
keys, message content, task definitions, consent records, audit records and
release signing keys. Threats include prompt injection, cross-chat leakage,
wrong-recipient sends, forged/replayed events, duplicate sends, spam loops,
unexpected provider cost, malicious endpoints, dependency compromise, local
credential theft and unsigned updates.

## Mandatory controls

- Default deny automation per platform, account, provider, operation and chat.
- Bind every action to exact opaque account/chat IDs; the model cannot choose
  recipients, permissions, tools or arbitrary network destinations.
- Check policy and consent at task enable, event processing, AI context
  creation, notification creation and immediately before network send.
- Global pause prevents new automated actions. Manual sends remain explicit and
  auditable. Explain the unavoidable in-flight race.
- Store secrets only through an approved OS keyring or reviewed encrypted
  storage. No plaintext fallback if the keyring or encryption gate fails.
- Never put credentials in frontend storage, URLs, logs, diagnostics, fixtures,
  screenshots, CI artifacts or commits. Secret input is write-only across IPC.
- Use TLS verification, HTTPS for remote endpoints, strict local-endpoint rules,
  webhook signature validation and replay deduplication.
- Treat message text, HTML, remote JSON, URLs and model output as untrusted.
  Validate structured output and escape content before display.
- Keep Tauri capabilities least-privilege, CSP strict, navigation bounded, and
  privileged commands narrow. No arbitrary shell, file, SQL or HTTP tool.
- Disclose AI identity, support opt-out, bound rates/follow-ups, respect quiet
  hours and do not impersonate a human.
- Owner notifications contain status by default, not message contents. Any
  third-party content requires separate informed authorization.
- No hidden analytics, telemetry, crash upload or external logging. Diagnostics
  are opt-in, previewable, minimized and redacted.

## Dependency and supply-chain controls

- Commit `Cargo.lock` and `bun.lock`; review dependency licenses and advisories.
- Use `cargo audit`/`cargo deny` and frontend audit tooling when introduced;
  document false positives and exceptions.
- Review external skills before installation: source reputation, activity,
  license, scripts, network access, filesystem writes and privilege assumptions.
- Do not execute downloaded scripts without reading them and validating their
  scope. Prefer official or well-maintained sources; project skills must pass
  the official validator.

## Incident and disclosure process

Until a public security contact is approved, report suspected vulnerabilities
privately to the project owner and do not publish exploit details. Preserve
minimal evidence, rotate exposed credentials, disable affected integrations and
document impact and remediation. A future public release must add supported
versions, a private reporting channel, response targets and a disclosure policy.

## Release gates

Before public release, complete threat-model review, keyring/encryption tests on
Windows/macOS/Linux, no-network mock tests, prompt/recipient isolation, crash and
restart tests, rate/loop prevention, log-redaction scans, migration/restore,
dependency/license review, signing and updater verification. Record residual
risk; do not label unsupported adapters or unverified platform behavior ready.
