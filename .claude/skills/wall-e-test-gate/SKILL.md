---
name: wall-e-test-gate
description: Run before claiming any WALL-E phase, milestone or change passed, is done, or is ready for review — runs the exact Rust and Bun check commands and reports real exit codes, never invented results or test counts.
---

# WALL-E test gate

Source: `WALL-E-Master-Plan.md` §08 and `docs/TESTING_STRATEGY.md`.

**No phase or milestone is "done" or "passed" unless each command below ran in
this session and its exact result is reported.** A command not run is
`NOT RUN` with the reason — never PASS. A successful build is not evidence
the desktop app starts.

## Commands (repo root)

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo check --workspace --locked
bun install --frozen-lockfile
bun run lint
bun run typecheck
bun run test
bun run build
```

Conditional:
- Desktop init, lifecycle, IPC, tray or background-runtime changed →
  `bun run tauri build --debug` **and** a real startup smoke test
  (`bun run tauri dev` bounded with `timeout`, confirm the process stays up
  with no panic). Record GUI-level checks as `NOT RUN` if no display.
- Native Telegram feature touched → its feature-gated tests against a
  source-built TDLib; otherwise record as `NOT RUN`.

## Reporting rules
- Capture each command's exit code (`; echo "exit=$?"`).
- Quote test counts only as printed by the tool (e.g. `91 passed, 2 ignored`).
- On failure, report the failing command and the relevant output; do not
  rerun-until-green without fixing or explaining flakiness.
- Default tests are offline and synthetic: no real credentials, accounts,
  messages, network, external AI or sends.
- Windows/macOS evidence comes from native CI runners only; never infer it from
  Linux.
- Record the results table in `docs/STATUS.md` (see `wall-e-status-tracker`).
  A phase may be `PARTIAL` or `BLOCKED`; never skip a policy blocker to mark
  completion.
