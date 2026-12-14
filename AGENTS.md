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
- Telegram text may reach an AI provider only as defined in ADR-0026,
  ADR-0027 and ADR-0032: owner opt-in globally and per chat; automatic replies
  only in one-to-one chats set to Auto, or in groups set to Auto where the
  owner is the owner or an administrator (re-checked before every reply) and
  only to messages that mention the owner or reply to the owner, with the
  auto-reply switch on, the automation gate open and rate limits respected.
  With the owner's "reply to everyone" switch (ADR-0035, off by default),
  one-to-one chats whose mode the owner never chose may also get automatic
  replies, only when Telegram confirms (before every reply) that the other
  side is a regular user, not a bot, Saved Messages or a Telegram service
  account; chats set to Off or Suggest, groups and channels are excluded. Owner decisions (ADR-0028) may notify
  only the owner's configured targets and accept answers only from them.
  Conversation tasks (ADR-0034) may write to one one-to-one chat the owner
  scheduled, with global AI access on and the automation gate open, within
  the task's message, time and follow-up limits and the shared rate limits;
  the owner can stop them at any time.
  Check-in tasks (ADR-0037) may post the owner's goal (AI-written from the
  goal only) and reminders to the people the owner chose, in a group the
  owner administers (re-checked before every send) or in existing one-to-one
  chats, with the automation gate open and the shared rate limits; answers
  are detected by rules and are never sent to an AI provider.
  The task assistant (ADR-0038) sends the owner's own chat messages, draft
  fields, group titles, task names and attachment text (as untrusted data)
  to an AI provider; it never sends chat history or IDs, and it creates
  tasks only after the final report and the owner's Create command.
  Its `/` commands (ADR-0039) are parsed in Rust from one registry whose
  risk level is never taken from the AI; they call the same functions as the
  pages, their results are not sent to an AI provider, and key-like
  messages are blocked before any AI call. `/send` sends only the owner's
  own verbatim text to one existing chat after a preview, Confirm and a
  10-second Cancel window, with the automation gate open and the shared
  rate limits; every chat command is logged (IDs only, no texts) for 30
  days.
- Do not expose keys or session credentials in logs, UI state, diagnostics,
  commits or CI artifacts.
- Run relevant format, lint, test and build checks and record exact results in
  `docs/STATUS.md`.
- Whenever desktop initialization, lifecycle, IPC or background-runtime code
  changes, run a real application startup smoke test. A successful build or
  automated test suite is not evidence that the desktop process starts.

## Phase discipline

Phase 0 is the foundation only: environment report, Cargo/Bun workspace, Tauri
skeleton, CI matrix, ADRs and status documentation. Phase 1, Phase 2 and Phase
3 are finalized on local `main`. Phase 4 remains finalized on local `main` at
`d7fc597`; the reviewed native Telegram foundation is at `801723a` on
`feat/telegram-native-transport` and is included in the current
`feat/encrypted-storage` branch. The native slice is feature-gated, uses the
official TDLib JSON boundary, and exposes only a readiness probe in the desktop
shell; the live transport remains unregistered and has no live authentication.
The encrypted-storage implementation is owner-review pending on
`feat/encrypted-storage`. Do not enable live personal-account sessions,
production inbound webhooks, real personal messages, external AI or automatic
sending beyond the documented authorized adapter boundary.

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

Phase -1 through Phase 3 and the reviewed Telegram foundation are complete
locally. Local `main` is at `d7fc597`; native transport preparation is active on
its feature branch. Linux x86_64 has a source-built TDLib verification, while
native Windows/macOS CI evidence and signed packaging remain release-process
blockers. Unavailable credential stores fail closed; they are never replaced
with plaintext files or SQLite values.

The runtime-startup incident was fixed and reviewed before Phase 4 was merged
locally. Any future desktop initialization, lifecycle, IPC or background
runtime change must repeat a real application startup smoke test; a successful
build is never proof of successful application execution. The native TDLib
feature must also be tested against a source-built library on native runners.
Encrypted file-backed storage must use SQLCipher through the injected
credential-vault port, fail closed when the vault is unavailable or a key is
missing, and never silently convert plaintext files. Do not start Phase 5.
By owner decision (ADR-0033) release builds allow live Telegram sign-in and a
Linux `.deb` built with `scripts/build-linux-release.sh` is for the owner's own
machines only; public distribution still requires cross-platform evidence,
signed packaging and owner review.
