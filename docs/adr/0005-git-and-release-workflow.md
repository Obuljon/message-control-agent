# ADR 0005: Git, review and release workflow

- Status: Accepted for local finalization; owner review still required before remote publication
- Date: 2026-12-06

## Context

The repository has an existing Git directory but no commits or confirmed remote.
The project handles secrets, private messages and cross-platform release
artifacts, so history, branches and release evidence must be controlled before
implementation accelerates.

## Alternatives considered

- Commit directly on `master` was rejected for feature work because it weakens
  review isolation.
- Force-pushed or rewritten shared history was rejected because it harms audit
  evidence.
- Tagging arbitrary local builds was rejected because releases need native,
  reviewed and reproducible artifacts.

## Decision

Adopt the branch prefixes, Conventional Commits, atomic commit rules, review
severity model, SemVer/tagging rules and secret exclusions in
`docs/GIT_WORKFLOW.md`. Local commits are authorized for this finalization pass;
remote creation and pushing remain out of scope.

## Consequences

Changes remain easy to inspect and release history can support incident review.
The process adds a review step and may delay unreviewed changes; that trade-off
is intentional for security-sensitive automation.

## Revisit when

Revisit after a remote repository and contributor policy exist, then align branch
protection, required checks, signing and release ownership with that service.
