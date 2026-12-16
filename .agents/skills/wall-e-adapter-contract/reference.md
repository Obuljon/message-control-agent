# Adapter reference

From `WALL-E-Master-Plan.md` §02. Platform research status, not test evidence.

## Contract scope (planned)
Connect, disconnect, health, capabilities, list authorized chats, fetch
permitted history, receive updates, send text, optional delivery reconciliation.
The adapter declares account type (bot, business, personal where officially
supported), supported operations, eligibility, policy revision, AI processing
status and messaging restrictions. A push transport may implement an equivalent
update stream. Runtime handles polling cancellation, cursors, retry,
account-scoped rate limits, connection states and deduplication.

## Platform matrix
| Platform | Integration | Gating |
|---|---|---|
| MAX | Official Bot API (`https://dev.max.ru/docs-api/`) | Bot eligibility, authorized chats only, ~30 rps published — configure lower per-account limits; verify current limits |
| Telegram | Official client API (TDLib JSON, feature-gated) or Bot API | AI/data-use terms restrictive → AI denied; no scraping or session extraction |
| WhatsApp | Business Platform | Eligibility, opt-ins, windows/templates, fees; not a personal inbox |
| Instagram | Official messaging API | Professional accounts, review, windows |
| Viber | Official Bot API | Bot eligibility, commercial terms, webhooks |
| Mock | In-process (`wall-e-runtime/src/mock.rs`) | Synthetic data only |

## Credentials
Bot tokens / sessions stored in the OS secret store via `wall-e-platform`.
Never exposed in logs or UI after save. Webhook-only platforms: direct
local-only support is blocked until an optional, separately reviewed relay is
designed. No mandatory hosted backend.

## Adapter release gate
Document actual account type, authorization, chat access, allowed
inbound/outbound operations, AI policy, limits, cost, reconnect behavior and
test evidence. Mock success is not live success. Feature states: planned,
blocked, experimental, verified. Each connector is independently disableable.
No live integration becomes default-enabled because the code compiles.
