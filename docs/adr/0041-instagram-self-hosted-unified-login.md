# ADR-0041: Instagram for self-hosted users: bring your own Meta app, two login setups

- Status: withdrawn (owner decision, 2026-12-14). Superseded by ADR-0042; the
  implementation was removed from the code base. Kept as a record.
- Date: 2026-12-14
- Amends: ADR-0040 (Instagram professional messaging)
- Related: ADR-0009 (credential vault), ADR-0011 (no public webhook in a
  local-only app), ADR-0026/0027 (AI access)

## Context

WALL-E is an open-source, self-hosted desktop app. Anyone installs it on their
own computer and connects their own messengers. ADR-0040 connected Instagram
through the "Instagram API with Instagram Login" for the owner's own Meta app.

Meta has since changed the setup that new apps get. Facts from Meta's
documentation, read on 2026-12-14:

| Fact | Source |
|---|---|
| New Instagram API features ship only on Unified Login. Existing Instagram Login integrations keep working, with no end date yet. Newly created apps cannot set up the Instagram API with Instagram Login. | [migration guide] |
| Unified Login lets an Instagram professional account connect by logging in with Instagram **or** Facebook. No Facebook Page is needed. | [migration guide], [overview] |
| Only professional accounts (Business or Creator) are served. Personal accounts switch in the Instagram app first; switching during login is not supported at launch. | [overview], [unified get started] |
| Login link: `https://www.facebook.com/dialog/oauth?client_id=<META_APP_ID>&config_id=<CONFIG_ID>&redirect_uri=<REDIRECT_URI>&response_type=code`. Optional `display=popup` and `prompt=login`; `prompt=login` "always show[s] both the Facebook and Instagram login options". `config_id` replaces `scope`. | [unified get started] |
| `state` is "passed back to you, unchanged, in your redirect URI". A cancelled login redirects with `error_reason=user_denied&error=access_denied&error_description=…`. | [manual flow] |
| Code exchange: `GET https://graph.facebook.com/v27.0/oauth/access_token?client_id=<META_APP_ID>&client_secret=<META_APP_SECRET>&code=<CODE>`. Use the **Meta** app ID and secret, not the Instagram app ID and secret. The manual flow also lists `redirect_uri`, which must match the dialog's. | [unified get started], [unified authentication], [manual flow] |
| Exchange response: `{"access_token", "token_type", "expires_in"}`. | [manual flow] |
| The token is a Business Integration System User access token. "Whether the access token expires depends on your configuration"; the configuration preview shows it. When a token stops working, "stop retrying and ask your client to connect again". Instagram User tokens from Instagram Login do not work with Unified Login. | [unified authentication], [migration guide] |
| Refreshing uses the BISU Token Management API (`POST /{CLIENT_BUSINESS_ID}/system_user_access_tokens`, needs `business_management` and `appsecret_proof`). | [facebook login for business] |
| Host `graph.facebook.com` (examples use `v27.0`). Account discovery: `GET /me/assigned_instagram_accounts?fields=id,username` returns `{"data":[{"id","username"}],"paging":{…}}`, needs `instagram_basic`. The `id` equals the `user_id` that `/me` returns under Instagram Login. | [migration guide] |
| Endpoint moves: conversations `graph.instagram.com/me/conversations` becomes `graph.facebook.com/{ig-user-id}/conversations`; send `graph.instagram.com/{ig-user-id}/messages` becomes `graph.facebook.com/{ig-user-id}/messages`. "Most request bodies stay the same." Message IDs use a different format, so stored IDs must not be reused. | [migration guide] |
| Conversation, message and send shapes (Instagram Login pages): `data[].id`, `updated_time`; `messages.data[].id`; `id, created_time, from{id,username}, to.data[], message`; send body `{"recipient":{"id"},"message":{"text"}}`, response `{"recipient_id","message_id"}`. Only the 20 most recent messages have details. Text is UTF-8, at most 1000 bytes. | [conversations api], [messaging api] |
| Permissions: `instagram_basic` and `instagram_manage_messages` are required and always in the default configuration (`instagram_business_*` was renamed to `instagram_*`). | [unified permissions], [unified get started] |
| The "API setup with Unified login" tab appears only for apps owned by a business portfolio. Testers are invited as "Instagram Tester" and accept on Instagram on the web (Settings → Website permissions → Apps and websites → Tester invites). "Generate token" shows the token only once. Test users are not supported. Login through the Instagram app is not supported at launch. | [migration guide], [unified get started] |
| Standard Access is "intended for apps that will only be used by people who have roles on them"; an app "only for a business I own or manage" needs no App Review. Advanced Access needs App Review and Business Verification. | [overview], [app review] |
| Eligibility errors: "(#10) … account type is not business or creator", "(#200) … disabled access to Instagram Direct Messaging …" (turn on "Allow access to messages"), "(#10) App is missing the instagram_manage_messages permission". | [unified troubleshooting] |

Not stated on any page that was read: whether `http://localhost` is accepted
as a redirect URI (every page asks for HTTPS), and rate limits for the
Unified Login messaging calls. The overview gives 2 calls per second per
account for the Conversations API.

[migration guide]: https://developers.facebook.com/documentation/instagram-platform/instagram-api-with-instagram-login/migration-guide
[overview]: https://developers.facebook.com/documentation/instagram-platform/overview
[app review]: https://developers.facebook.com/documentation/instagram-platform/app-review
[unified get started]: https://developers.facebook.com/documentation/instagram-platform/instagram-api-with-unified-login/get-started
[unified authentication]: https://developers.facebook.com/documentation/instagram-platform/instagram-api-with-unified-login/authentication
[unified permissions]: https://developers.facebook.com/documentation/instagram-platform/instagram-api-with-unified-login/permissions
[unified troubleshooting]: https://developers.facebook.com/documentation/instagram-platform/instagram-api-with-unified-login/eligibility-and-troubleshooting
[facebook login for business]: https://developers.facebook.com/documentation/facebook-login/facebook-login-for-business
[manual flow]: https://developers.facebook.com/documentation/facebook-login/guides/advanced/manual-flow
[conversations api]: https://developers.facebook.com/documentation/instagram-platform/instagram-api-with-instagram-login/conversations-api
[messaging api]: https://developers.facebook.com/documentation/instagram-platform/instagram-api-with-instagram-login/messaging-api

## Alternatives

1. **One shared WALL-E Meta app with App Review.** Rejected:
   - it needs a central app secret, which cannot be shipped safely in an
     open-source desktop app;
   - every user would be served by an app they do not control, which needs
     Advanced Access, App Review and Business Verification;
   - it adds a WALL-E-run party to every user's messages.
2. **Keep only Instagram Login.** Rejected: newly created Meta apps cannot
   set it up, so new users could not connect at all.
3. **Support only Unified Login.** Rejected: owners with an older app and a
   working Instagram Login setup would have to migrate for no gain.
4. **Unofficial or private Instagram APIs, password login, scraping.**
   Rejected, as in ADR-0040 and `AGENTS.md`.
5. **Bring your own Meta app and support both setups.** Chosen.

## Decision

1. **Bring your own Meta app.**
   - Each user creates their own Meta app and adds their own Instagram
     professional account as an Instagram Tester.
   - The app serves only the user's own account, so Standard Access is
     enough and no App Review is needed.
   - There is no central server and no shared app secret. WALL-E stays
     local-only, for the reasons in ADR-0011.
2. **Two setups**, which the user picks to match what their Meta app shows.
   The choice is stored as `setup` in `instagram.json`:
   - `instagram_login` (default, so files written before this ADR keep
     working): unchanged from ADR-0040.
   - `unified_login`:
     - Meta app ID, `config_id` and redirect URI as plain settings;
     - the Meta app secret in the keyring under its own key
       (`instagram:meta-app:secret`, separate from
       `instagram:app:secret`);
     - the login link and code exchange as verified above, with a random
       `state` (10-minute life) and `prompt=login`;
     - accounts from `/me/assigned_instagram_accounts`; when several are
       shared, the user picks one;
     - conversations and send on
       `graph.facebook.com/v27.0/{ig-user-id}/…`, messages on
       `graph.facebook.com/v27.0/{id}`, with the same field lists and
       parsers as Instagram Login.
3. **Never mix setups.**
   - The account record stores the setup that issued its token.
   - Switching setup signs the account out (the token is deleted from the
     keyring).
   - Switching setup or account replaces the in-memory client, so cached
     conversation and message IDs are never reused.
4. **Token lifecycle.**
   - Instagram Login keeps the 60-day token and the refresh rule of
     ADR-0040.
   - Unified Login does **not** refresh. Meta's refresh API needs
     `business_management` and `appsecret_proof`, which the default
     configuration does not include.
   - The expiry from `expires_in` is stored when Meta reports one. An
     expired token, or a token Meta rejects, moves the account to "sign in
     again".
5. **Token fallback.** A token from "Generate token" in the App Dashboard
   works for both setups and goes through the same account check. A Unified
   Login token without a reported expiry is used until Meta rejects it.
6. **Unchanged from ADR-0040:**
   - secrets only in the OS keyring, never in React state, SQLite, logs,
     diagnostics or error texts;
   - Meta's error text is never shown, and `reqwest` errors are never
     formatted;
   - no webhooks; polling only while the Chats page is open;
   - the 24-hour reply window, checked in Rust;
   - one-to-one text only;
   - no AI on Instagram text and no automatic replies.
7. **Setup guide.** The Instagram panel becomes a five-step guide: account
   type, Meta app and setup choice, tester invite, login settings, IDs and
   sign-in. It shows only the fields of the chosen setup and links each step
   to Meta's documentation. "Done" ticks are kept in `localStorage`; they hold
   no data, only step names. `docs/INSTAGRAM_SETUP.md` has the same steps and
   troubleshooting.

## Consequences

- New Meta apps can connect.
- Each user spends some time in the Meta dashboard. For Unified Login this
  includes a business portfolio and a configuration.
- Unified Login tokens may need a new sign-in when the configuration gives
  them an expiry.
- The conversation and message response shapes on `graph.facebook.com` are
  taken from the migration guide ("Most request bodies stay the same") and the
  Instagram Login reference. Meta publishes no separate Unified Login
  messaging reference yet, so the live checklist must confirm them.

## Revisit when

- Meta publishes a Unified Login messaging reference, or retires Instagram
  Login.
- A loopback redirect is confirmed.
- Users ask for token refresh through the BISU Token Management API, which
  needs `business_management` in the configuration.
- An optional relay for webhooks is proposed.

## Implementation status (2026-12-14)

Done:

- adapter: `SetupKind`, split traits (`InstagramTransport` for data,
  `InstagramLoginAuth`, `UnifiedLoginAuth`), `ReqwestUnifiedTransport`,
  `unified_authorize_url`, `validate_config_id`, `parse_unified_token`,
  `parse_assigned_accounts`; 8 new offline tests, 21 in total;
- desktop: settings fields, separate keyring key, `set_instagram_setup`,
  `select_instagram_account`, per-setup login and token fallback, cache reset
  on setup or account change; 5 new tests;
- UI setup guide with en/uz/ru texts;
- `docs/INSTAGRAM_SETUP.md` and the README section.

Open:

- live checklist on a real Unified Login app (owner only);
- background poller;
- AI amendment.
