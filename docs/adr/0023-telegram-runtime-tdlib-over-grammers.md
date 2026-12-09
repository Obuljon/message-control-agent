# ADR-0023: Retain TDLib as the authoritative Telegram runtime

- Status: accepted for the native Telegram client MVP
- Date: 2026-12-10

## Context

WALL-E already has a feature-gated native TDLib 1.8.71 JSON boundary with
account-scoped sessions, QR and phone authorization states, encrypted local
storage integration, chat/history operations, updates and manual text sending.
The client task also requested an evaluation of `grammers-client` and
`grammers-session` 0.12 before introducing another runtime.

## Options considered

### TDLib

TDLib is the current authoritative runtime. It provides the full Telegram
client behavior, asynchronous `updateAuthorizationState` lifecycle, QR login
through `requestQrCodeAuthentication`, local database and file management, and
the update-driven dialog/message model. The existing boundary already maps
these operations into WALL-E account-scoped contracts.

### Grammers 0.12

Grammers provides direct Rust MTProto types, login helpers, session traits and
an update stream. It is a technically viable alternative and would offer more
direct control over Telegram schema operations. However, adding it now would
duplicate the native runtime, session ownership, authorization state machine,
update supervision and security review. Its public upstream GitHub repository
is archived/read-only and points to a moved repository, so adopting it would
also require a fresh maintenance and compatibility review before production
use. The requested version is a new dependency surface not present in the
locked workspace.

## Decision

Retain TDLib as the single authoritative Telegram runtime for this MVP. Do not
add `grammers-client` or `grammers-session` and do not create a second Telegram
runtime. Preserve the existing TDLib QR implementation and account-scoped
session boundary.

The existing adapter contracts remain the compatibility boundary for future
messengers. Any future runtime replacement requires a separate ADR, migration
plan, session compatibility strategy, and proof that all existing
authorization, isolation, recovery, update and message behavior remains
available.

## Consequences

- No duplicate MTProto runtime or second background update loop is introduced.
- Existing synthetic tests and native readiness evidence remain applicable.
- TDLib native packaging and cross-platform verification remain release work.
- Missing client features such as binary media and automatic persisted-account
  rehydration remain explicit follow-up limitations rather than being silently
  replaced by Grammers.
