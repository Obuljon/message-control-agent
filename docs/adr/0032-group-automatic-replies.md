# ADR-0032: Automatic replies in groups the owner owns or administers

- Status: proposed (owner decisions, 2026-12-12; review pending)
- Date: 2026-12-12
- Amends: ADR-0027 (automatic replies) point 3; updates the AGENTS.md rule

## Context

The owner wants the AI chatbot to work in Telegram groups where they are the
owner or an administrator. Asked, the owner chose: reply only when someone
mentions the owner or replies to the owner's message, and enable each group
separately, accepting that members' messages reach the AI provider.

## Decision

1. **Eligibility.** Auto can be set for a group only when TDLib reports the
   account as `chatMemberStatusCreator` (still a member) or
   `chatMemberStatusAdministrator` (`getMe` + `getChatMember`). The role is
   checked again before every reply; anything else, including an error,
   means no reply (fail closed). Channels stay excluded.
2. **Trigger.** A group reply is prepared only for the newest message from
   someone else that mentions the owner (`textEntityTypeMention` with the
   owner's username, compared case-insensitively, or
   `textEntityTypeMentionName` with the owner's user ID; UTF-16 offsets,
   at most 20 mentions per message) or replies to one of the owner's own
   messages in the loaded history. Incoming group messages without a mention
   or a reply never schedule a task (TDLib group IDs are negative). No reply
   when the owner wrote after the trigger, and each trigger is answered at
   most once (newest answered ID kept per chat in memory, recorded before
   sending). Untriggered attempts are not logged.
3. **Reply.** Sent as a Telegram reply to the trigger message. The prompt
   adds a group rule (reply only to that message, one short message, ignore
   other chatter, do not address everyone, do not moderate) on top of the
   existing rules (untrusted conversation, no decisions, no invented state,
   general knowledge, owner texts). Members' messages are prefixed with their
   numeric ID. Owner decisions (ADR-0028) are not used in groups.
4. **Unchanged.** Global AI access, the auto-reply switch, the automation
   gate, the delay, rate limits (15 s per chat, 20 per chat and 60 in total
   per hour) and the `WALL-E:` marker apply as in ADR-0027.

## Consequences

- Up to 15 recent messages of other group members are sent to the AI
  provider for each reply; the UI says so when Auto is on in a group.
- Mentions of the owner through other means (for example a plain name
  without an entity) are not detected; this keeps false triggers low.
- A reply to an owner message older than the loaded history page is not
  recognised.
- The answered-message memory is lost on restart; the "owner wrote after the
  trigger" check and the newest-message rule still prevent most repeats,
  but a mention could be answered again after a restart if nobody wrote
  since.
