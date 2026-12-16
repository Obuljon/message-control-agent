# ADR-0042: Meta platforms (Instagram, WhatsApp) are out of scope

- Status: accepted (owner decision, 2026-12-14)
- Date: 2026-12-14
- Supersedes: ADR-0040, ADR-0041
- Related: ADR-0011 (local-only, no public webhook), ADR-0013/0023 (Telegram
  client through TDLib)

## Context

The owner wants WALL-E to be an open-source desktop app that anyone installs
and then connects their messengers with an ordinary sign-in, the way Telegram
works through its official client API (TDLib).

Meta offers no client API for personal accounts:

- Instagram messaging is available only to Business or Creator accounts,
  through a Meta app the user must register, with a 24-hour reply window and
  no group chats. Serving other people's accounts needs Meta App Review, and
  new Meta apps must use Unified Login (business portfolio, configuration ID).
- WhatsApp offers only the WhatsApp Business Platform, not personal accounts.

Unofficial "private API" or browser-automation clients would give personal
accounts but break Meta's terms, risk users' accounts being locked and need
the users' passwords; `AGENTS.md` forbids them.

ADR-0040 and ADR-0041 implemented the official Instagram path (Instagram Login
and Unified Login). The owner judged that it does not meet the goal of a simple
sign-in for everyone.

## Decision

1. WALL-E does not connect to Instagram, WhatsApp or other Meta messaging
   platforms. All Meta-specific code, settings, UI and guides are removed:
   the `adapters/instagram` crate, the desktop Instagram commands, the
   Instagram panel and setup guide, the merged Telegram + Instagram chat list,
   `docs/INSTAGRAM_SETUP.md`, the WhatsApp and Instagram cards on the Accounts
   page, and the `Whatsapp`/`Instagram` values of `Platform` (stored values
   still deserialize to `Platform::Unknown` through `#[serde(other)]`).
2. Telegram, MAX, Viber, the mock messenger and the AI features are unchanged.
   The Chats page is back to its per-account Telegram view.
3. Unofficial clients for Meta platforms are not accepted.

## Consequences

WALL-E covers Telegram (full client), MAX and Viber (bot APIs). Any future Meta
integration needs a new ADR that explains how it reaches the "ordinary sign-in
for everyone" goal through an official API.

## Revisit when

Meta publishes an official client API for personal Instagram or WhatsApp
accounts, or the owner changes the goal (for example, business-only support).
