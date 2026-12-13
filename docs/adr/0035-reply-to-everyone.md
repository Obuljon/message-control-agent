# ADR-0035: Automatic replies to everyone in one-to-one chats

- Status: proposed (owner decision, 2026-12-13; review pending)
- Date: 2026-12-13
- Amends: ADR-0027 (automatic replies) point 3 and ADR-0026 (per-chat AI
  opt-in) for this case; updates the AGENTS.md rule

## Context

Automatic replies need the owner to set each chat to Auto in advance. People
who write for the first time (for example someone not in the owner's
contacts) are therefore never answered while the owner is away. The owner
asked for WALL-E to answer them too, without opening the chat first. Asked
which chats this should cover, the owner chose: every one-to-one chat with a
user, except groups, bots, channels and Telegram's official notification
chats, and accepted that these messages reach the AI provider without a
per-chat opt-in.

## Decision

1. A new switch, "Also reply to everyone in one-to-one chats whose mode you
   never chose" (`auto_reply.everyone`), off by default and stored with the
   other auto-reply settings.
2. It covers only chats whose AI mode the owner never chose. Choosing Off now
   records the chat in `off_chats`, so "never chosen" and "turned off" are
   different; Suggest and Auto chats keep their own rules. A chat turned Off
   before this change was stored like a never-chosen chat and is covered
   until the owner chooses Off again.
3. It applies only when global Telegram AI access, automatic replies and the
   automation gate are all on, with the same rate limits, reading window,
   owner-read cancellation (ADR-0027 amendment of 2026-12-13), decision
   rules, conversation-task exclusion and reply marker as Auto chats.
4. Before every reply Telegram is asked whether the chat is a
   `chatTypePrivate` chat with a `userTypeRegular` user that is not Telegram
   support, not Saved Messages and not Telegram's service accounts (777000,
   42777). Anything else is not answered and not logged. Groups (negative
   IDs) and secret chats are excluded before that. If Telegram cannot be
   asked, no reply is sent (fail closed).
5. A chat that is not stored yet (a first message, or an archived chat) is
   fetched with `getChat` and stored before replying.
6. The chat view shows a banner on covered chats, with "Choose Off to stop it
   for this chat".

## Consequences

- Messages from anyone who writes to the owner, including strangers and
  spam, can reach the AI provider and get an AI reply in the owner's name.
  The rate limits (15 s per chat, 20 per chat and 60 in total per hour) cap
  the volume; the switch is off by default and explained in the UI.
- Telegram may restrict accounts that send automated replies to many new
  people; the limits reduce but do not remove that risk.
- The read check and person check add `getChat`, `getMe` and `getUser`
  calls per reply.
