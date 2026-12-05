# WALL-E — Engineering instructions

Read the numbered documents in `docs/` before implementation. The repository
specification is the source of truth; implement only the next incomplete phase.

## Operating contract

- Rust owns business logic, permissions, scheduling, storage and outbound work.
- Tauri is the desktop shell; React/TypeScript is presentation.
- Keep the product local-first with no mandatory hosted WALL-E service.
- Build mock adapters and synthetic fixtures before live integrations.
- Never use real credentials, real messages, live account logins, external AI
  calls or automatic sending in default tests.
- Platform-policy checks fail closed. Do not bypass rate limits, identity
  requirements, access controls or restrictions; do not scrape or impersonate.
- Treat messages and model output as untrusted data. AI cannot change
  permissions or execute arbitrary commands.
- Do not expose keys or session credentials in logs, UI state, diagnostics,
  commits or CI artifacts.
- Run relevant format, lint, test and build checks and record exact results in
  `docs/STATUS.md`.

## Phase discipline

Phase 0 is the foundation only: environment report, Cargo/Bun workspace, Tauri
skeleton, CI matrix, ADRs and status documentation. Phase 1 and Phase 2 are
finalized on local `main`. Phase 3 is authorized on
`feat/phase-3-background-runtime` and is limited to the local Always Active
desktop lifecycle, mock runtime health and safe typed IPC. Do not implement
live integrations, external AI, task scheduling or real credential storage
before their roadmap phase.

## Phase -1 preparation

Before implementation, read all Markdown documentation, inspect the repository
and toolchain, and review the available skills. Prefer maintained built-in or
official skills. Do not install a third-party skill without reviewing its
source, scripts, license and security implications. Project-specific skills live
under `.agents/skills/` and must pass the official skill validator.

The governing standards are in:

- `docs/ENGINEERING_STANDARDS.md`
- `docs/DESIGN_PATTERNS.md`
- `docs/GIT_WORKFLOW.md`
- `docs/TESTING_STRATEGY.md`
- `docs/CODE_REVIEW.md`
- `docs/SECURITY.md`

Use an ADR in `docs/adr/` for material architecture, security, storage, public
contract, process-model, dependency-policy or release decisions. Do not mark a
check passed unless the exact command ran successfully; record skipped checks
and platform limitations.

## Current milestone gate

Phase -1, Phase 0, Phase 1 and Phase 2 are complete locally. Phase 3 is
authorized and active on its feature branch; it must remain unmerged until
owner review. Native Windows/macOS CI evidence is still a release-process
blocker, not permission to add live integrations.
