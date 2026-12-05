# ADR 0004: Project-specific skill policy

- Status: Proposed for owner review during Phase -1
- Date: 2026-12-06

## Context

The available built-in skills cover several adjacent concerns, but no verified
maintained skill provides the full WALL-E combination of Rust/Tokio, Tauri 2,
React/TypeScript, SQLx/SQLite, TDD, security and native CI. External skills may
execute scripts or alter files and therefore require supply-chain review.

## Alternatives considered

- Install the first Tauri/Rust skills.sh result was rejected because the best
  candidate inspected had one commit and zero GitHub stars despite an Apache-2.0
  license.
- Install many generic skills was rejected because overlapping instructions can
  conflict and increase routing noise.
- Rely only on model knowledge was rejected because project-specific safety and
  architecture invariants need a durable local source.

## Decision

Use maintained built-in skills where they clearly apply, including Bun,
React/TypeScript best practices, input validation, background jobs, review,
security review, Git/repository workflows and UI/writing review. Create three
small project-specific skills under `.agents/skills/`:

- `walle-rust-tauri-architecture`
- `walle-storage-testing`
- `walle-review-security-ci`

Create them only with the official skill-creator initializer, validate them with
the official validator, and review any future external skill's source,
instructions, scripts, license, network access and filesystem/privilege effects
before installation.

## Consequences

Project invariants are discoverable and versioned with the repository. The
`.agents/` path currently requires an approved permission exception in this
workspace, and skill content must be kept concise to avoid duplicating the
engineering documents.

## Revisit when

Revisit when an official or demonstrably maintained skill covers the same scope
with stronger evidence, or when project skills drift from the approved standards.
