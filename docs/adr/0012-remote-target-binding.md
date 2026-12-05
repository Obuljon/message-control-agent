# ADR-0012: Bind outbound requests to explicit remote targets

- Status: accepted for Phase 4
- Date: 2026-12-06

## Context

WALL-E stores internal account, chat and recipient identifiers separately from
platform identifiers. A messenger adapter must not guess a remote destination
from an internal identifier, and an outbox intent must remain in the same
account and chat scope as its authorization request.

## Alternatives

1. Let each adapter derive remote IDs from internal IDs. Rejected because it
   permits accidental cross-account sends and couples storage IDs to APIs.
2. Put an untyped remote ID string on every send request. Rejected because a
   user target and a chat target have different platform semantics.
3. Carry an explicit typed `RemoteTarget` and validate outbox scope before
   adapter dispatch.

## Decision

`AuthorizedSend` carries `RemoteTarget::User(RemoteId)` or
`RemoteTarget::Chat(RemoteId)`. The authorized send boundary rejects requests
whose outbox account or chat differs from the authorization scope before
enqueue or adapter invocation. Adapters may support only the target variants
that their official API exposes.

## Consequences

Adapters remain independent of local database identifiers and can test exact
remote query selection. Existing mock fixtures must provide synthetic remote
targets. Outbox payloads still require the Phase 1 repository's transactional
idempotency and isolation checks.

## Revisit when

Revisit if a future platform requires typed multi-recipient or media targets;
extend the enum with a new capability and contract test rather than accepting
an untyped escape hatch.
