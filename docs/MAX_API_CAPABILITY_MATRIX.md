# MAX official Bot API capability matrix

Research date: 2026-12-06. Sources are official MAX documentation only.

| Capability | Official evidence | Phase 4 disposition |
|---|---|---|
| Account type | Bot API and business platform documentation describe chat bots, not personal-account sessions. | Bot accounts only; personal accounts denied. |
| Bot registration | Verified organization, individual entrepreneur or self-employed profile; moderation before publication. | User guidance and eligibility status required. |
| Authentication | Bot token issued after creation; send it in `Authorization: <access_token>`, not query parameters. | Credential vault only; never log or return token. |
| Identity test | `GET /me` returns bot identity and capabilities metadata. | Implemented connection test. |
| Incoming events | `POST /subscriptions` webhook is the production mechanism; `GET /updates` long polling is development/testing only. | Parser implemented; production inbound transport disabled without compliant relay. |
| Long polling | Uses `/updates` and a `marker`; cannot coexist with webhook and is not production-suitable. | Test/development transport only; not advertised as production. |
| Webhook | HTTPS, trusted certificate, public port 443, optional `X-Max-Bot-Api-Secret`; one endpoint per bot constraint. | Documented blocker for local-only desktop operation. |
| Text sending | `POST /messages`, `user_id` or `chat_id`, text up to 4000 characters. | Implement authorized text only. |
| Chat discovery | `GET /chats` is not available for listing all bot chats; IDs arrive through subscriptions/updates. | Capability denied; retain only explicitly observed IDs. |
| Contact/member discovery | `GET /chats/{chatId}/members` is for group chats/channels and requires appropriate access. | Not exposed in initial adapter. |
| Message history | `GET /messages` exists with access/admin restrictions and bounded count. | Not exposed in initial adapter. |
| Rate limits | Official send documentation limits a conversation to two messages per second; event docs cite 30 requests/second maximum for the API host. | Adapter validates limits and maps 429/retry metadata; runtime remains bounded. |
| Errors | Official methods document 401 auth failures, 403 access failures, 405/500 and structured error codes/messages. | Map to sanitized typed errors; never include response bodies or tokens. |
| Delivery guarantees | API response confirms accepted message object, but no project-safe guarantee of recipient delivery. | Persist outbox intent; ambiguous outcomes are not blindly resent. |
| AI/automation | Official bot eligibility and messaging permissions do not authorize arbitrary AI processing or personal-account access. | AI disabled; consent and policy remain independent gates. |
| Central backend | Production webhook requires a public endpoint; local-only desktop polling is not production-supported. | No mandatory WALL-E backend; inbound production support remains blocked/optional. |

Official sources:

- https://dev.max.ru/docs-api/
- https://dev.max.ru/docs-api/methods/GET/me
- https://dev.max.ru/docs-api/methods/GET/updates
- https://dev.max.ru/docs-api/methods/POST/subscriptions
- https://dev.max.ru/docs-api/methods/POST/messages
- https://dev.max.ru/docs-api/methods/GET/chats
- https://dev.max.ru/docs-api/objects/Update
- https://dev.max.ru/help/chatbots/
