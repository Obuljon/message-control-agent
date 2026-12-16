# WALL-E mandatory security controls (full text)

From `WALL-E-Master-Plan.md` §07. `docs/SECURITY.md` is the governing repo copy;
if they differ, `docs/SECURITY.md` wins.

## Threat model
Assets: account credentials, AI keys, chat content, task definitions, recipient
identities, DB keys, release signing keys.
Threats: prompt injection via messages, cross-chat data leaks, malicious custom
endpoint, untrusted HTML, compromised dependency, local credential theft,
forged webhook/event, duplicate sends, spam loops, unexpected billing,
malicious update, stale authorization, wrong-recipient sends.

## Mandatory controls
- Default deny automation per chat, provider, operation and platform. Only the
  account owner may configure rules; participant consent and platform policies
  are independently required. Respect account age/eligibility; no circumvention.
- Check policy at task enable, event processing, AI context creation,
  notification creation and immediately before network send. Revocation
  cancels queued actions. Global pause prevents new automated actions; manual
  sending is a separate explicit operation. Explain unavoidable in-flight races.
- Bind all actions to exact account/chat IDs; the model cannot select arbitrary
  targets. AI receives only scoped necessary context, never credentials. Treat
  model output as untrusted; validate structured values. No arbitrary tools or
  shell access.
- Disclose AI identity to recipients; provide opt-out, bounded rates, quiet
  hours and follow-up caps. No undisclosed impersonation, unsolicited campaigns
  or covert monitoring.
- Notify owner with status by default, not message contents. Third-party
  notifications need an explicitly selected authorized recipient and separate
  permission for any content. Sensitive/private requests go to owner review.
- No raw passwords/tokens in frontend storage, URLs, logs, exported diagnostics
  or repository. OS keyring, encrypted sessions, reviewed encrypted DB. Never
  fall back to plaintext if the vault fails. Limit local file permissions.
  Clear secret references and revoke sessions on disconnect where supported.
- TLS verification always on; remote endpoints HTTPS; local endpoint
  restrictions; no arbitrary URL fetch from message or model. Validate webhook
  signatures/secrets, deduplicate replays, reject unknown accounts.
- Tauri least-privilege capability allowlist; strict CSP; no remote pages with
  IPC privileges; escape message text; sanitize permitted markup; disable unsafe
  navigation; validated IPC payloads and size limits.
- Dependency locks and license/security review; cargo audit/deny as
  appropriate; frontend dependency checks; protect CI secrets; signed artifacts
  and verified updater. No automatic install of unsigned binaries.
- No hidden analytics, crash upload or external logging. Opt-in sanitized
  diagnostics with user preview. Redact message bodies and secrets by default.
  User-controlled retention and deletion. Explain data sent to each external
  provider before enabling AI.

## Release gates
Threat-model review; secret storage and encryption tests on all supported OSes;
no-network mock tests; policy tests; prompt-injection and recipient-isolation
tests; crash/restart tests; rate/loop prevention; log redaction scan;
migration/backup restore; dependency and signing review. Document residual
risks; never label the app secure because it compiles. No live real-account
smoke tests without explicit authorization and eligible accounts.
