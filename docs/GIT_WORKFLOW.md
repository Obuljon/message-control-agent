# Git workflow

Status: required workflow, prepared during Phase -1 on 2026-12-06.

## Repository state

The repository already contains a Git directory and now uses `main` as its
primary local branch. The Phase -1/Phase 0 finalization history is local and
reviewable; no remote is configured or confirmed by this preparation pass. Do
not rewrite history or push without explicit owner authorization.

## Branches

Use short-lived branches from the project default branch:

- `feat/<topic>` — user-visible capability
- `fix/<topic>` — defect correction
- `refactor/<topic>` — behavior-preserving structure change
- `test/<topic>` — tests and fixtures
- `docs/<topic>` — documentation and ADRs
- `chore/<topic>` — tooling/dependency maintenance
- `security/<topic>` — security hardening or remediation

Do not use branches named `main`, `master`, `release`, `prod` or `hotfix` for
ordinary work. Keep one coherent change per branch.

## Commits

Use Conventional Commits:

```text
<type>(<scope>): <imperative summary>
```

Allowed types include `feat`, `fix`, `refactor`, `test`, `docs`, `chore`,
`build`, `ci` and `security`. Keep commits atomic, buildable when practical,
and explain security or migration consequences in the body when needed.

Examples:

- `docs(standards): define Rust and Tauri ownership rules`
- `test(storage): cover duplicate inbound event rejection`
- `ci: run locked checks on native runners`

Do not mix formatting churn, generated artifacts, unrelated refactors or secrets
into a feature commit. Generated lockfiles belong in the same commit as the
manifest change that caused them.

## Review and merge

- Inspect status and diffs before and after every change.
- Do not commit until the change is complete, reviewed and required checks pass.
- Require a review for security, storage, adapter, capability, release and
  public-contract changes.
- Squash or merge according to repository policy once established; do not force
  push or rewrite shared history.

## Versioning and releases

- Use SemVer only after the owner approves a public versioning policy.
- `0.y.z` denotes pre-1.0 instability; do not imply compatibility guarantees.
- Release tags use `v<major>.<minor>.<patch>` and are created only from a
  reviewed, reproducible commit.
- Release artifacts must be built on native runners, signed where supported,
  checked for secret leakage, and accompanied by tested install/upgrade notes.
- License selection, branding clearance, signing identity and updater policy are
  open decisions and require ADRs before public release.

## Never commit

API keys, OAuth tokens, messenger sessions, personal messages, local SQLite
databases, OS keychain exports, `.env` files, signing keys, private certificates,
`target/`, `node_modules/`, crash dumps or unreviewed generated binaries.
