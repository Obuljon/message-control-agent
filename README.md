# WALL-E

WALL-E is a planned local-first desktop application for user-approved messaging
workflows. The product targets Rust, Tauri 2, React/TypeScript, Tailwind CSS and
Bun on Windows, macOS and Linux.

## Current status

The repository now contains a minimal Tauri desktop shell and a small Rust
workspace. It is intentionally mock-only: no messenger adapters, credentials,
database, AI provider, scheduler or automated send exists yet.

Phase -1 engineering preparation is complete pending final verification. Phase 0
is locally complete pending native Windows/macOS CI. Phase 1 has not started.

See [docs/STATUS.md](docs/STATUS.md), [docs/ENVIRONMENT.md](docs/ENVIRONMENT.md),
[docs/ARCHITECTURE_AUDIT.md](docs/ARCHITECTURE_AUDIT.md) and
[docs/PHASE_1_PLAN.md](docs/PHASE_1_PLAN.md) for the implementation record,
audit and next-phase plan.

## User guide

The Assistant chat answers "how do I…" questions from the built-in guide in
[apps/desktop/src-tauri/guide/](apps/desktop/src-tauri/guide/) (English,
Uzbek, Russian; ADR-0043). Edit those files when a page or command changes;
the tests fail if a page or command has no guide topic.

## Local checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check --workspace --locked
bun install --frozen-lockfile
bun run lint
bun run typecheck
bun run test
bun run build
```

The Tauri desktop build additionally requires the native prerequisites listed in
the official Tauri documentation and verified in the environment report.
