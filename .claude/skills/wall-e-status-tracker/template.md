## <Workstream title>

Phase: <phase / milestone> — <IN_PROGRESS | PARTIAL | BLOCKED | COMPLETE_PENDING_REVIEW>

What changed (actual):
- <file or component> — <change>

ADRs: <link or "none">

Verification for this work:

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS / FAIL (exit N) / NOT RUN — reason |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | |
| `cargo test --workspace --locked` | PASS — <counts as printed> |
| `cargo check --workspace --locked` | |
| `bun run lint` | |
| `bun run typecheck` | |
| `bun run test` | |
| `bun run build` | |
| Desktop startup smoke (if lifecycle/IPC changed) | |

Remaining blockers:
- <blocker>

Next action: <one concrete step>
