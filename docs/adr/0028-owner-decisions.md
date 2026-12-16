# ADR-0028: Asking the owner when a conversation needs their decision

- Status: accepted (owner decision, 2026-12-11)
- Date: 2026-12-11
- Extends: ADR-0027 (automatic replies)

## Context

With automatic replies, AI answers people as the owner. Some messages need
the owner's own decision (meetings, money, promises, other people's details).
The owner wants AI to ask them on up to two of their own Telegram accounts
and then answer according to their decision.

## Decision

1. **Settings** (`DecisionSettings`, off by default): up to two notify
   targets (`me` for Saved Messages, `@username` or a numeric user ID), a
   message sent to the other person while waiting (empty = silent), a
   reminder delay (default 30 min, 0 = none), optional owner rules, and the
   notification language (taken from the UI language when saved).
2. **Detection.** For chats in Auto mode, the AI is asked for a JSON plan:
   `reply` or `ask_owner` (question + up to 4 options). The system prompt lists
   default decision categories plus the owner's rules and keeps the
   untrusted-data instruction. Unreadable or truncated JSON is never sent to
   a person.
3. **Asking.** WALL-E sends, from the conversation's account, a message to
   each target: `WALL-E: Qaroringiz kerak #D<n>`, the quoted message, the
   question and numbered options. Targets must resolve to one-to-one chats.
   Auto-replies never run in target chats. One open decision per chat; while
   it is open, the chat gets no further auto-replies. Limits: 20 open
   decisions, 30 requests per hour. One reminder; expiry after 24 hours.
4. **Answering.** Only messages in a target chat count: incoming messages
   from the other account, or the owner's own messages in Saved Messages.
   WALL-E's own messages (prefixed `WALL-E:`) are ignored. The decision is
   identified by `#D<n>` in the text, by replying to the notification, or —
   when exactly one decision is open — by any message. A number picks an
   option. The owner can also answer in the app. The first answer wins.
5. **Applying.** AI writes the reply that conveys the decision, using the
   chat context; it is sent with the `WALL-E:` marker setting, unless the
   automation gate is closed. The owner receives a confirmation (or failure)
   at the targets. Decisions and outcomes are listed on the AI Models page
   and emitted as `telegram-decision` events. Decisions are kept in memory
   and do not survive a restart.

## Consequences

- Personal decisions are no longer improvised by the AI in Auto chats.
- The other person's message is forwarded (quoted, max 300 characters) to
  the owner's own accounts.
- Answers from anyone other than the configured targets are ignored.
