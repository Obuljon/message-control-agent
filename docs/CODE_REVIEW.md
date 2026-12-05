# Code review standard

Status: required review standard, prepared during Phase -1 on 2026-12-06.

Reviewers assess behavior, correctness, security, maintainability and evidence.
Compilation alone is not a review result.

## Review order

1. Read the task, requirements and relevant ADRs.
2. Inspect the complete diff, surrounding code and tests.
3. Check ownership and dependency direction.
4. Check failure, cancellation, retry, restart and idempotency behavior.
5. Check security, authorization, secrets, logging and capability scope.
6. Check cross-platform and user-visible behavior.
7. Run required commands and record actual results.

## Findings

- Blocker: security vulnerability, data loss, wrong-recipient send, secret
  exposure, bypassed policy, broken migration, or a failure that makes the
  feature unsafe to ship.
- High: likely correctness or reliability defect, unbounded behavior, missing
  authorization, unsafe retry, contract break or untested critical path.
- Medium: maintainability, portability, observability or test gap that should be
  fixed before merge unless explicitly accepted.
- Low: localized clarity, naming or documentation improvement with no material
  risk.

Findings include file/line evidence, impact, conditions, and a concrete fix.
Questions and non-blocking suggestions are labeled separately from findings.

## Architecture checklist

- Is each state value owned by exactly one layer?
- Does business logic stay out of Tauri commands and React components?
- Are ports narrow and dependencies directed inward?
- Are external IDs opaque and contracts versioned?
- Are errors typed and actionable without leaking secrets?
- Are locks, transactions, queues, retries and cancellation bounded?
- Is an ADR required for the decision?

## Security checklist

- Is authorization checked at enable, event, context, notification and send?
- Are exact account/chat IDs used rather than names or model-selected targets?
- Are secrets absent from frontend storage, logs, URLs, diagnostics and tests?
- Are capabilities, CSP, navigation and input validation least-privilege?
- Are messages and AI output treated as untrusted?
- Are duplicate, replay, opt-out, rate-limit and unknown-delivery cases safe?

## Evidence and disposition

Conclude with one of:

- PASS — required checks and review evidence are complete; no unresolved
  blocker.
- INCOMPLETE — no blocker found, but a required check or platform is unverified.
- BLOCK — a blocker must be fixed before merge.

Unverified native OS checks, live policy checks and release signing checks stay
explicitly listed even when local tests pass.
