# ADR-0037: Check-in tasks — daily assignment, response tracking and reminders for a group of people

- Status: implemented (owner request and choices 2026-12-13; owner review
  pending; not tested live)
- Date: 2026-12-13
- Extends: ADR-0019 (task scheduler), ADR-0027 (automatic replies),
  ADR-0028 (owner decisions), ADR-0032 (groups the owner administers),
  ADR-0034 (conversation tasks), ADR-0036 (AI connection pool)

## Context

The owner wants to tell a fixed set of people (members of a group) every day
what work they must do, let AI write and send that message, check after a set
time who has read it and who has answered, and remind only those who have not
answered.

Today this is not possible:

- Conversation tasks (ADR-0034) work in one one-to-one chat each and refuse
  groups ("conversation tasks work only in one-to-one chats").
- No task action sends to several people at once or tracks each person.
- Follow-ups are triggered by silence in one chat, not by per-person
  read/answer state; Telegram read marks are not used for outgoing messages.
- There is no report of who answered.
- A recurring conversation task cannot start while the previous run's mission
  in the same chat is still open.

## Decision

1. **Action.** New scheduler action `TaskAction::TelegramCheckIn`
   (`telegram_check_in`), validated in `wall-e-core`:
   - `account_id`;
   - `delivery`: `Group { chat_id }` or `Direct { chat_ids }`;
   - `recipients`: 1..50 Telegram user IDs (for `Group`, chosen from the
     group's members; for `Direct`, the people of the chosen one-to-one
     chats);
   - `goal` (≤ 2,000 characters): what the work is; the AI writes the message
     from it unless `message` (≤ 2,000) is given, which is sent verbatim;
   - `check_after_minutes` 15..1,440: when answers are first checked;
   - `reminders` 0..3 and `reminder_interval_minutes` 15..1,440;
   - `answer_rule`: `ReplyOrMessage` (default) or `ReplyOnly` (point 4);
   - `close_after_hours` 1..24 (default 20, must end before the next run).
   Schedules are the existing one-time, interval, daily and weekly ones.
2. **Eligibility (fail closed).**
   - `Group`: the account must be the group's creator or an administrator
     (`getChatMember`, as ADR-0032), checked when the task is saved and again
     before every send. Channels are excluded.
   - `Direct`: each chat must be an existing one-to-one chat of the account
     with message history (no cold messages to strangers).
   - Global Telegram AI access is required only when the AI writes a message;
     a verbatim `message` with no AI reminders works without it. The
     automation gate (pause/emergency stop) always applies.
3. **Round.** Each firing creates a `CheckInRound` (one per task run). Any
   still-open round of the same task is closed first, so daily runs never
   overlap. The round stores per recipient: `sent_message_id`, `read`,
   `answered`, `answer_message_id`, `reminders_sent`, `status`.
   - `Group`: one message is posted in the group; recipients are mentioned
     with `textEntityTypeMentionName` (by user ID, no username needed), at
     most 20 mentions per message, split into several messages if needed.
   - `Direct`: the same text is sent to each chat, at most one send every
     2 s, within the shared rate limits (ADR-0027).
   The "WALL-E:" marker setting applies.
4. **Answer detection** (live TDLib updates during the round, plus one history
   scan at each check so answers given while the app was closed count):
   - `Group`, `ReplyOnly`: a message from the recipient that replies to one
     of the round's messages;
   - `Group`, `ReplyOrMessage`: that, or any message from the recipient that
     mentions the owner;
   - `Direct`: any message from the recipient after the round's message.
   Detection is rule-based, not AI-based: member messages are not sent to an
   AI provider for this. Whether the answer is good enough is the owner's
   call from the report.
5. **Read detection.**
   - `Direct`: the chat's `last_read_outbox_message_id` ≥ the round's
     message means read.
   - `Group`: `getMessageViewers` when the message reports
     `can_get_viewers` (Telegram allows it only in small groups and for a
     limited time, and people can hide read times). Otherwise read is
     `unknown`. Read state is shown in the report but never decides a
     reminder; only "answered" does.
6. **Checks and reminders.** At `check_after_minutes` after the round's
   send, and then every `reminder_interval_minutes` up to `reminders` times,
   the round re-checks answers and reminds only recipients who have not
   answered:
   - `Group`: one message replying to the original post and mentioning only
     the non-answered recipients;
   - `Direct`: a reply to the original message in each such chat.
   Reminder text is AI-written from the goal and the reminder number (short,
   polite, no pressure, no new demands), or a fixed template when AI is not
   available or not allowed. A recipient who answers is never reminded again.
7. **Report.** When the round closes (`close_after_hours`, or earlier when
   everyone answered) the owner gets a desktop notification without content
   and, if owner decisions (ADR-0028) are configured, a short summary on the
   notify accounts: answered / not answered / read state per recipient, with
   names. The Tasks page shows the current round live and the last 30 rounds.
8. **Interaction with other features.**
   - During an open round, automatic replies (ADR-0027/0032/0035) still run
     as configured; the check-in itself never converses. If the owner wants
     a conversation with someone, a conversation task (ADR-0034) is started
     separately.
   - A recipient's message counts as an answer even if WALL-E auto-replied to
     it.
   - AI calls go through the AI connection pool (ADR-0036); a round in which
     all connections are busy waits as defined there, and a missing AI answer
     falls back to the template (reminders) or fails the run (opening
     message), recorded in the run history.
9. **Storage.** Rounds hold third-party personal data (names, IDs, message
   IDs, statuses, the round's own sent texts and, by owner choice 5, the text
   of each recipient's answer, at most 1,000 characters each), stored
   in SQLCipher (`0007_telegram_check_ins.sql`), bound to the account and
   removed with the task or the account. Rounds older than 30 days are
   deleted. Open rounds survive restart; due checks missed while the app was
   closed run once at startup, never as a burst of reminders.
10. **IPC and events.** `list_telegram_check_in_rounds`,
    `close_telegram_check_in_round`, `remind_now` (one manual reminder to
    the current non-answered recipients), `list_group_members_for_check_in`;
    event `telegram-check-in`.

## Consequences

- The owner can delegate a daily assignment to a group and see who answered
  without reading every chat; only non-answered people are reminded.
- Mentions and repeated reminders can be seen as spam by members and by
  Telegram; limits (≤ 3 reminders, ≥ 15 min apart, ≤ 50 recipients, admin-only
  groups, no cold DMs) reduce but do not remove that risk.
- Read state in groups is often `unknown`; it is informational only.
- "Answered" means "wrote something that matches the rule", not "did the
  work". A short "ok" counts as an answer.
- When the app is not running, messages are not sent and checks wait until
  it starts; the schedule does not catch up missed days (ADR-0019).

## Owner choices (2026-12-13)

1. Delivery: **both offered**; each task chooses `Group` (post with
   mentions) or `Direct` (one-to-one chats).
2. Answer rule default: **any answer** (`ReplyOrMessage`); `ReplyOnly`
   stays available per task.
3. Message: **the AI writes the daily message from the goal**; a verbatim
   `message` stays optional.
4. Defaults (asked; the owner did not change them): first check after 3 h,
   2 reminders, 2 h apart; editable per task within point 1's ranges.
5. Answer text: **stored and shown in the report** (encrypted, at most
   1,000 characters per answer, deleted with the round after 30 days, with
   the task or with the account). Answer texts are still never sent to an AI
   provider for answer detection.

## Tests (offline, mock TDLib and Mock AI provider)

- Group round with 3 recipients: one replies, one mentions the owner, one is
  silent → `ReplyOrMessage` marks two answered; one reminder mentions only
  the silent one.
- `ReplyOnly`: a mention without a reply does not count.
- Direct round: `last_read_outbox_message_id` update marks read; read without
  answer still gets a reminder.
- Answer between check and reminder → no reminder for that person.
- 45 recipients in a group → mentions split into 3 messages of ≤ 20.
- Non-admin group, channel, or missing one-to-one chat → task refused on
  save and the run fails closed if the role changes later.
- Daily task fires while the previous round is open → previous round closed
  and reported, new round starts.
- Pause/emergency stop during a round → no sends; resuming continues checks
  without a burst.
- Restart with an open round and a missed check → exactly one check at
  startup.
- AI unavailable → reminder uses template; opening message without `message`
  fails the run with a reason.

## Implementation notes (2026-12-13)

- Core: `TaskAction::TelegramCheckIn` with `CheckInDelivery`
  (`group` / `direct`), `CheckInRecipient` and `CheckInAnswerRule`
  (default `reply_or_message`); limits are validated in
  `crates/wall-e-core/src/scheduler.rs`. `TaskActionExecutor::execute` now
  receives the task id so a round can be tied to its task.
- Storage: SQLCipher table `telegram_check_in_rounds` (migration 0007),
  cascading with the task and the account; rounds older than 30 days are
  deleted when the module loads.
- Telegram transport: four new methods, each `Unsupported` by default (fail
  closed): last read outgoing message id, chat members
  (`searchChatMembers` + `getUser`, at most 200, bots marked, deleted users
  skipped), message viewers (`getMessageViewers`) and sending text with
  `textEntityTypeMentionName` entities (offsets in UTF-16 units).
- Desktop module `telegram_check_ins.rs`: start, deliver, check, remind,
  close and report; a 60 s ticker; live answers from incoming batches plus a
  history scan at every check.
- TDLib returns a temporary id from `sendMessage`; the real ids of sent
  posts are read back from chat history after a 2 s settle.
- Read state: in groups a viewer list can only mark "read" (otherwise
  "unknown"); in direct chats the last read outgoing message id is used.
- Rate limits: `reserve` is counted once per group post or reminder, not per
  mention chunk; direct messages wait 2 s between people. Each send takes
  the chat's AI turn (ADR-0036) so a check-in never interleaves with an
  automatic reply in the same chat.
- Saving a check-in task requires the Telegram client to be ready and
  re-checks the admin role or the one-to-one chats; the run re-checks again.
- The task name shown in reports is the goal's first line (60 characters).
- "Remind now" sends a reminder and counts it per person but does not use up
  a scheduled reminder. While paused, a due reminder waits and is sent once
  after resume; a missed check after restart runs once.
- Tests: 9 module tests (answer rules, other chats and the owner never count,
  no reminder bursts, no reminder after close, 20 mentions per message,
  report, prompts carry only the goal, JSON round trip), 2 core validation
  tests, 3 storage tests, 1 UTF-16 mention test, strict TDLib response
  parsing, 6 frontend tests. The mock-TDLib end-to-end scenarios listed above
  (admin role change mid-round, restart with an open round) are covered only
  by the pure-function tests, not by a full mock run.
