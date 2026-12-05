---
name: walle-review-security-ci
description: "Review WALL-E changes for security, Git discipline, code quality, and native Windows/macOS/Linux CI evidence."
---

# WALL-E review, security and CI

Use this skill for code review, security review, Git workflow, CI/CD changes,
release preparation, or quality-gate decisions in WALL-E.

## Git workflow

- Inspect status and existing diffs before editing; preserve unrelated work.
- Use short-lived branches named `feat/`, `fix/`, `refactor/`, `docs/`,
  `test/`, `chore/` or `security/` plus a concise topic.
- Use Conventional Commits with one purpose per commit. Do not rewrite history,
  force-push or push remotely without explicit authorization.
- Keep commits atomic and reviewable. Never commit secrets, credentials, session
  stores, personal messages, local databases, build output or signing keys.
- Do not create a real commit until the change is complete, reviewed and its
  required checks are recorded.

## Security review

Check authorization and exact account/chat binding at task enable, event intake,
AI context creation, notification creation and immediately before network send.
Review for prompt injection, cross-chat leakage, wrong-recipient sends, replay
and duplicate events, rate/loop abuse, unsafe custom endpoints, broad Tauri
capabilities, secret exposure, insecure logs, dependency risk and unsigned
updates.

Default deny: unknown capabilities, missing consent, unavailable keyring,
unclear delivery, unsupported platform policy, and unverified credentials.
Reject arbitrary shell/file/network/model tools. Do not treat compilation as a
security result.

## Cross-platform CI gates

- Run native GitHub Actions jobs on Windows, macOS and Linux; do not infer
  compatibility from cross-compilation alone.
- Required gates are formatting, Rust lint, Rust tests, locked dependency check,
  frontend lint/typecheck/tests/build, dependency/security checks and documented
  Tauri packaging/manual smoke tests where the runner supports them.
- Any change to desktop initialization, lifecycle, IPC or background runtime
  must include a real application startup smoke test. A successful build is not
  a substitute; unavailable GUI interaction must be reported as a blocker.
- PR CI uses no production credentials. Live integration checks are opt-in,
  separately authorized and never part of default CI.
- Report each command and platform separately. A skipped runner is not a pass.

## Review output

Report findings by severity with file/line evidence, impact, exploitability or
regression risk, and a concrete remediation. Finish with tested commands,
unverified gates, residual risk and an explicit PASS, BLOCK or INCOMPLETE result.
