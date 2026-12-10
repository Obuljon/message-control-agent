---
name: wall-e-status-tracker
description: Use at the end of any work session that changed the WALL-E repository, and after every implementation milestone — updates docs/STATUS.md with date, phase, actual changes, exact commands and exit codes, remaining blockers and next action.
---

# WALL-E status tracker

`docs/STATUS.md` is the project's record of truth. Update it before ending any
session that changed the repo (skip only for read-only sessions).

## Steps
1. Read the top of `docs/STATUS.md` (header bullets + latest section) and
   `git status` / `git log -1 --oneline`.
2. Update the header bullets: `State`, `Date` (absolute, YYYY-MM-DD),
   `Branch`, working-tree state, relevant commit hashes.
3. Add or update **one** section for this work using
   [template.md](template.md). Edit the existing section for the same workstream
   instead of appending a duplicate.
4. Fill the verification table only with commands that actually ran (from
   `wall-e-test-gate`). Unrun checks are `NOT RUN — <reason>`.
5. Update `## Remaining blockers` if a blocker was cleared or discovered.
6. State the single next action, within the current phase gate in `AGENTS.md`.

## Rules
- Report actual changes only; don't describe planned work as done.
- Don't claim integrations, encryption, installers or cross-platform support
  exist until implemented and verified.
- Never paste secrets, tokens, real message content or personal account data.
- If an ADR was added or changed, link it.
