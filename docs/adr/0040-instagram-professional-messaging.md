# ADR-0040: Instagram login and chats through the official professional-account API

- Status: withdrawn (owner decision, 2026-12-14). Superseded by ADR-0042; the
  implementation was removed from the code base. Kept as a record.
- Date: 2026-12-14
- Related: ADR-0009 (credential vault), ADR-0011 (MAX: no public webhook in a
  local-only app), ADR-0017, ADR-0022 (Telegram client MVP boundary),
  ADR-0026/0027 (AI access and automatic replies), ADR-0039 (`/accounts`)
- Amended by: ADR-0041 (bring-your-own Meta app for every self-hosted user;
  "Instagram API with Unified Login" next to Instagram Login, because newly
  created Meta apps cannot set up Instagram Login any more)

## Context

The owner wants Instagram next to Telegram: sign in from WALL-E, see the chat
list, read a conversation and reply. The master plan lists Instagram as a
required target "not promising personal-account inbox access", and `AGENTS.md`
forbids scraping, impersonation and bypassing platform restrictions.

Facts from Meta's documentation (checked 2026-12-14):

- Messaging is available only to **professional accounts** (Business or
  Creator). Since 2024-07-23 the *Instagram API with Instagram Login*
  (`graph.instagram.com`) works without a linked Facebook Page.
- Permissions: `instagram_business_basic`,
  `instagram_business_manage_messages`.
- Login: `https://www.instagram.com/oauth/authorize` (`client_id`,
  `redirect_uri` that exactly matches a URI registered in the App Dashboard,
  `response_type=code`, `scope`, `state`). The code is single-use, valid for
  one hour, and the redirect appends `#_`, which must be stripped. Exchange at
  `POST https://api.instagram.com/oauth/access_token` (needs the app secret),
  then `GET graph.instagram.com/access_token?grant_type=ig_exchange_token` for a
  60-day long-lived token. Refresh with
  `GET graph.instagram.com/refresh_access_token?grant_type=ig_refresh_token`
  when the token is at least 24 h old and not expired; an expired token cannot
  be refreshed.
- Conversations: `GET /me/conversations` (or `/<IG_ID>/conversations`); messages
  of one conversation: `GET /<CONVERSATION_ID>?fields=messages`. Sending:
  `POST /me/messages` to the user's Instagram-scoped ID (IGSID).
- Real-time inbound delivery is by webhook, which needs a public HTTPS
  endpoint. Group messaging is not supported. Messages read through the API
  are not marked as read in the Instagram app. Messages from non-followers
  sit in the Requests folder.

The owner's account is currently personal; the owner will switch it to a
Creator account and already has a Meta developer app.

## Alternatives

1. **Unofficial private API** (username/password session, e.g. instagrapi-style
   libraries). Rejected: violates Instagram's terms, risks the owner's account
   being locked, handles the raw password, and breaks `AGENTS.md`.
2. **Instagram API with Facebook Login** (Page-linked). Rejected for now: needs
   a Facebook Page and Page token for no extra capability the owner needs.
3. **Instagram API with Instagram Login**, polling instead of webhooks, one
   professional account, one-to-one text first. Chosen.

## Decision

1. **Account and app.** One Instagram professional account per WALL-E profile.
   The owner's own Meta app is used; the owner is an app admin and an
   Instagram tester, so Standard Access is expected to be enough without App
   Review (verify in step 1; fail closed with a clear message if Meta returns
   a permission error).
2. **Secrets.** Instagram App ID is a plain setting. Instagram App Secret and
   the long-lived access token live only in the `CredentialStore` (ADR-0009)
   under typed keys (`instagram/app-secret`, `instagram/<account>/token`).
   Neither reaches React state, SQLite, logs, diagnostics or the assistant
   chat; `/accounts` (ADR-0039) only opens the secure flow.
3. **Login flow.**
   - Rust builds the authorize URL with a fresh random `state` (kept in memory,
     10-minute life) and opens it in the system browser.
   - The redirect URI is an HTTPS page the owner controls (proposed:
     `https://obiljondev.org.uz/walle/instagram-callback`, a static page that
     only shows the address and a Copy button; it never receives the secret).
     The owner pastes the full callback address into WALL-E.
   - Rust checks `state`, strips `#_`, exchanges the code, then exchanges for
     a long-lived token, reads `/me?fields=user_id,username,account_type`, and
     refuses non-professional accounts.
   - Fallback: the owner may paste a long-lived token generated in the App
     Dashboard; it goes through the same `/me` check.
   - Whether Meta accepts a loopback redirect (`http://localhost`) is an open
     question for step 1; if it does, a loopback listener may replace the
     paste step in a later amendment.
4. **Token lifecycle.** The runtime checks once a day and refreshes when the
   token is older than 24 h and has at most 10 days left. Expiry or a
   revoked token moves the account to `NeedsLogin`; nothing retries with a
   dead token.
5. **Inbound (no webhook).** Like ADR-0011, WALL-E stays local-only and adds no
   relay. A supervised poller lists conversations every 20 s while the window
   is visible and every 60 s in the background, fetches messages only for
   conversations whose `updated_time` changed, and backs off on rate-limit
   responses (honour `Retry-After` and the usage headers). Cursors are stored
   per conversation so restarts do not re-import. The UI says that Instagram
   messages can arrive up to a minute late.
6. **Outbound.** Manual text replies only in this ADR, from the chat screen
   after the existing send checks (automation gate and shared rate limits).
   Instagram's standard messaging window applies: replies are allowed only
   within 24 h of the other person's last message; outside it the send box is
   disabled with an explanation, and Rust rejects the send as well.
7. **Scope of chats.** One-to-one conversations only (Inbox and Requests,
   shown with a label). Text first; incoming photo attachments may be shown
   from their URLs in a later step; no voice, video or story replies.
8. **AI.** Instagram text is **not** sent to any AI provider and no automatic
   replies are made under this ADR. Enabling AI for Instagram needs a separate
   amendment mirroring ADR-0026/0027 (global and per-chat opt-in, "WALL-E:"
   prefix, 24-hour window check before every automatic reply).
9. **Tests.** A `InstagramTransport` trait with a mock transport and synthetic
   JSON fixtures covers login exchange, `state` mismatch, `#_` stripping,
   non-professional account refusal, refresh rules, polling cursors, the
   24-hour window and error mapping. No live calls in default tests; a manual
   live checklist (like `TELEGRAM_LIVE_SIGNIN_CHECKLIST.md`) covers the real
   account.

## Implementation steps

1. Owner setup and verification: switch to Creator, Instagram product in the
   Meta app, owner added as Instagram tester, redirect URI registered, callback
   page published. Confirm that a token can call `/me/conversations` for the
   owner's account (records whether App Review is needed).
2. `adapters/instagram` crate: transport trait, `reqwest` transport (same
   dependency set as `adapters/max`), typed errors, fixtures and tests.
3. Login commands in the desktop layer: start login, submit callback, paste
   token fallback, sign out (deletes vault entries), status; Accounts page
   card with App ID input, secure App Secret input and the steps.
4. Token refresh job and `NeedsLogin` state; notification on expiry.
5. Poller, storage of conversations and messages, Chats screen with a platform
   filter and the Instagram chat view.
6. Manual send with the 24-hour window check; live checklist run by the owner;
   `docs/STATUS.md` updated with exact check results and a startup smoke test.

## Consequences

The owner gets an Instagram inbox in WALL-E without risking the account, at
the cost of a professional account, up to a minute of delay, no group chats
and the 24-hour reply window. The app secret lives on the owner's machine,
which is acceptable for a single-owner desktop app but rules out distributing
one shared app secret to other users; each user brings their own Meta app.

## Revisit when

Meta changes the login or messaging rules, a loopback redirect is confirmed,
the owner wants AI or automatic replies on Instagram, or an optional relay for
webhooks is proposed (needs its own security review, as ADR-0011 says).

## Implementation status (2026-12-14)

Done:

- `adapters/instagram`: transport trait, `reqwest` transport, login helpers
  (`state`, authorize URL, callback parsing with `#_`), token refresh rule,
  24-hour window, typed Graph errors (Meta's error text is never shown),
  cached client (conversation list at most every 15 s, each message looked
  up once). 13 offline tests.
- Desktop `instagram.rs`: commands for status, app settings, start/finish
  sign-in, token fallback, sign-out, chats, messages and send. App secret and
  token only in the OS keyring; `instagram.json` keeps App ID, redirect
  address and profile. The token is refreshed on use when due (point 4); no
  separate background job yet.
- One chat list: the Chats page merges every Telegram account and Instagram,
  newest activity first, with All / Telegram / Instagram filters and a
  platform tag on each row. Telegram chats now carry the time of their last
  message (`last_activity_unix` from TDLib `chat.last_message.date`).
- Instagram conversation view: polling every 15 s while open, manual text
  replies, the 24-hour window shown and enforced in Rust.

Differences from the decision above:

- Polling runs only while the Chats page is open (chat list every 30 s,
  open conversation every 15 s), not as a background runtime task. There are
  no desktop notifications for Instagram yet.
- Instagram messages are not stored in SQLite; they are held in memory.
- The Requests folder is not labelled yet.
- No callback page is needed: any HTTPS address registered as the redirect
  URI works, because the owner copies the address from the browser bar.

Open: owner setup and live checklist (step 1 and 6), background poller and
notifications, attachments, AI amendment.
