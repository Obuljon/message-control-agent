# ADR-0011: Restricted MAX Bot API integration

- Status: accepted for Phase 4
- Date: 2026-12-06

## Context

MAX is the preferred first real adapter, but official documentation distinguishes
bot accounts from personal accounts and requires public HTTPS webhooks for
production inbound delivery. The product remains local-first with no mandatory
WALL-E backend.

## Alternatives

1. Use unofficial personal-account sessions or scraping. Rejected because it
   bypasses platform policy and exposes private credentials.
2. Pretend long polling is production-ready. Rejected because MAX documents it
   for development/testing and prohibits concurrent webhook use.
3. Implement the documented bot subset and deny unsupported capabilities until a
   separately reviewed compliant webhook boundary exists.

## Decision

Implement MAX as an authorized bot adapter using `/me`, text `/messages`, the
documented `Authorization` header and sanitized typed errors. Keep synthetic
update normalization tests. Declare production inbound and chat discovery
unsupported in the local-only adapter because webhook delivery requires a
public HTTPS endpoint on port 443 and `GET /chats` is unavailable for listing.
Do not add a mandatory centralized relay, AI processing or personal-account
access.

## Consequences

The adapter can verify a bot and send authorized text where the runtime policy
allows it, but it cannot claim a complete local-only inbox integration. Users
must see these capability limitations. A future optional relay requires a new
architecture, authentication, webhook-signature and privacy review.

## Revisit when

Revisit if MAX changes official delivery modes, publishes a supported local
transport, or the project owner separately authorizes and reviews an optional
relay design.
