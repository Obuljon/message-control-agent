# ADR-0027: Automatic Telegram replies on the owner's behalf

- Status: accepted (owner decision, 2026-12-11)
- Date: 2026-12-11
- Amends: ADR-0026 (Telegram AI access: "nothing is sent automatically")

## Context

ADR-0026 let AI read owner-selected chats and draft replies that the owner
sent manually. The owner wants WALL-E to answer people for them without
approving each message.

## Decision

Each chat has an AI mode: **Off**, **Suggest** (ADR-0026) or **Auto**. An
automatic reply is sent only when, at send time, all of the following hold:

1. Telegram AI access is on (global switch).
2. Automatic replies are on (separate switch, default off).
3. The chat is in Auto mode. Auto can be set only for one-to-one chats;
   groups and channels stay at Suggest at most. (Amended by ADR-0032:
   groups the owner owns or administers may be set to Auto, with replies
   only to messages addressed to the owner.)
4. The runtime automation gate is open: automation is running, not paused,
   and no emergency stop is latched. Pausing or the emergency stop silences
   automatic replies immediately.
5. Rate limits allow it: at most one reply per chat every 15 seconds, 20 per
   chat and 60 in total per hour.

Behaviour:

- Incoming messages from other people (live TDLib updates only, never
  history backlog) schedule a reply after a configurable quiet period
  (default 20 s, 5–600 s). Each new message restarts the wait, so a burst
  gets one reply.
- Before calling the AI, the newest message is checked; if the owner already
  replied, nothing is sent. All switches are re-checked again after the AI
  answers and right before sending.
- (Amended 2026-12-13, owner request.) The quiet period is also the owner's
  reading window. After it, Telegram's `last_read_inbox_message_id` for the
  chat (updated when the owner reads on any device) is compared with the
  message the reply would answer: if the owner has read it, no reply is
  prepared. The check is repeated after the AI answers and before sending
  (or before asking the owner for a decision); reading in between cancels
  the reply. If the read state cannot be fetched, no reply is sent (fail
  closed). The AI request already in progress is not aborted, so its cost is
  still incurred. Reading a chat only in WALL-E does not mark it read in
  Telegram and does not count.
- The reply uses the ADR-0026 context (last 30 messages, untrusted-data
  system prompt) and the AI connection fallback chain.
- By default the reply starts with "WALL-E:" so recipients can see that AI
  wrote it; the owner can turn the marker off.
- Every attempt (sent, skipped with reason, failed) is kept in a bounded
  in-memory log shown on the AI Models page and emitted as the
  `telegram-auto-reply` event.
- The message forwarder only hands batches to the auto-reply scheduler; it
  still never calls an AI provider or a send path itself.

## Consequences

- AI speaks for the owner without per-message review and can be wrong. The UI
  states this, shows a banner in Auto chats, and keeps a reply log.
- Telegram may restrict accounts that send automated messages; the rate
  limits reduce but do not remove that risk.
- Automatic sending remains impossible unless the owner turns on three
  switches and resumes automation.

## Amendment (2026-12-13, ADR-0036)

Automatic replies no longer retry when another AI request runs: they go to a
free AI connection through the pool (ADR-0036), wait at most 60 s for one,
and are logged as Skipped ("all AI connections were busy") otherwise. One
chat is worked on by one job at a time.
