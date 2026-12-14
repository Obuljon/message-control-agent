# ADR-0034: Conversation tasks — a bounded AI agent for one scheduled conversation

- Status: proposed (owner request and choices, 2026-12-13; review pending)
- Date: 2026-12-13
- Extends: ADR-0019 (task scheduler), ADR-0026/0027 (Telegram AI access and
  automatic replies), ADR-0028 (owner decisions), ADR-0030 (note about the
  person)

## Context

The owner wants the scheduled-automation page to message a chosen friend at a
chosen time, continue the conversation from the friend's answers, and keep it
about a topic the owner gives and about that person — "like an AI agent loop".
Asked, the owner accepted these defaults: the AI writes the first message
unless the owner writes it; one-time and recurring schedules; 10 AI messages,
3 days and one follow-up after 24 silent hours by default, editable per task;
works in one-to-one chats even when the chat is not in Auto mode; a per-person
note that the AI can draft and the owner confirms.

## Decision

1. **Action.** A new scheduler action `TaskAction::TelegramMission`
   (`telegram_mission`): account, one-to-one chat (positive TDLib ID), goal
   (≤ 2,000 characters, line breaks allowed), optional exact first message
   (≤ 1,000), `max_messages` 1..30 (opening included), `duration_hours`
   1..168, `nudge_hours` 0 (off) or 1..72 and shorter than the duration.
   Validated in `wall-e-core`; older rows without `opening` still load.
2. **Run (mission).** When the task fires, the desktop executor starts a
   mission: it requires global Telegram AI access and the automation gate,
   a stored one-to-one chat of that account, no open mission in that chat and
   not one of the owner's decision chats. The mission is saved first, then the
   opening (owner text, or AI-written from the goal and recent history) is
   sent. Earlier messages are context only. A failure is recorded on the
   mission and in the task's run history (`TaskExecutionError::FailedWith`,
   a reason without message content).
3. **Loop.** Event-driven, never free-running. Each new message from the
   person schedules one debounced step (the auto-reply delay, at least 5 s);
   a step runs at most once at a time per mission. The AI returns one JSON
   plan, parsed strictly: `reply`, `ask_owner` (question and up to 4
   options) or `finish` (optional last message and a summary for the owner).
   Anything else is rejected and never sent. A minute ticker ends missions
   at their deadline and sends at most one AI-written follow-up per silence.
4. **Limits.** Every send re-checks global AI access and the automation gate,
   counts against the mission's message budget, and takes a slot in the shared
   automatic-reply rate limits (15 s per chat, 20 per chat and 60 in total per
   hour). The "WALL-E:" marker setting applies. Pause/emergency stop halts all
   missions; the owner can stop one at any time. While a mission is open in a
   chat, automatic replies skip that chat.
5. **Prompt.** Fixed role and untrusted-conversation rule, the owner's goal
   fenced between markers, then rules: stay on topic, agree only to what the
   task explicitly allows, send other decisions to the owner, do not claim to
   be the owner in person when asked directly; then the plan format, the
   general-knowledge and no-invented-status rules (ADR-0030) and the owner's
   texts (extra instructions, about.md, the note about the person, answer
   list) in the existing order.
6. **Owner decisions.** `ask_owner` uses ADR-0028 when it is configured
   (holding message, `#D` code, answer from the owner's accounts or the app).
   Without it the mission pauses with the question; the owner answers the
   person personally and resumes it.
7. **Results.** A finished mission keeps its summary (from the agent, or
   written from the conversation at the deadline or message limit). The owner
   gets a desktop notification without content and, when owner decisions are
   configured, the summary on the notify accounts.
8. **Storage.** Missions are personal data about a third party (goal, sent
   texts, summaries), stored as JSON in SQLCipher (`0006_telegram_missions.sql`,
   bound to the chat and removed with it or its account). The newest 100
   finished missions are kept. Open missions survive a restart.
9. **Note about the person.** The ADR-0030 note is edited in the task form; an
   "AI draft" command (`draft_telegram_chat_ai_note`) reads the chat's recent
   history (global AI access required) and returns a ≤ 1,000-character draft
   without sensitive categories; nothing is saved until the owner saves it.
10. **IPC.** `list_telegram_missions`, `stop_telegram_mission`,
    `resume_telegram_mission`, `delete_telegram_mission` (finished only),
    `draft_telegram_chat_ai_note`; event `telegram-mission`.

## Consequences

- The owner can delegate a whole short conversation, bounded by explicit
  limits, with progress and results visible on the Tasks page.
- Missions work in chats that are not in Auto mode: creating the task is the
  owner's opt-in for that chat. Global AI access and the gate still apply.
- The no-decision rule of automatic replies is relaxed only to what the goal
  explicitly allows; this is an instruction to the model, not a guarantee, so
  the message budget, logs, stop button and owner decisions remain the
  safeguards.
- Debounce and pending timers are in memory; after a restart an open mission
  continues with the next message from the person.

## Amendment (2026-12-13, ADR-0036)

Mission AI calls go through the parallel AI pool (ADR-0036) instead of
retrying while another request runs. A mission step, the opening message and
a follow-up hold the chat's turn, so an automatic or decided reply never runs
in the same chat at the same time.

## Amendment (2026-12-13, ADR-0039)

The assistant chat gains `/` commands (ADR-0039). `/mission` only passes the
owner's text to the ADR-0038 task chat. A mission is still created only from
the final report and the owner's Create command, within the limits of this
ADR. Chat commands have no write path of their own:

- `/pause`, `/resume` and `/stop` call the same functions as the pages and
  the tray;
- `/resume` needs an inline confirmation;
- read commands are never sent to an AI provider;
- messages that look like keys or tokens are blocked before any AI call and
  are not kept.
Step 2 of ADR-0039 adds `/note`, `/answers`, `/ai` and `/settings`. Each
change shows before → after, applies only after the owner's Yes, goes
through the existing IPC functions, and is refused if the value changed in
the meantime. API keys are never accepted in chat.
Step 3 of ADR-0039 (amendment 1) adds:
- the `@` picker (Rust keeps the picked chat; the AI sees only a text
  token);
- `/alias`;
- the "last choice first" order in choice cards. It only reorders the card;
  the owner still picks.

Aliases and last choices are kept in the AI settings file next to the answer
list and are never sent to an AI provider. The deterministic time parser
gives the AI its reading of the owner's latest message.
Step 4 of ADR-0039 adds optional structured fields (Address, Language,
Relationship, Birthday, Role) to the ADR-0030 note. They are stored as
"Key: value" lines above the free text in the same SQLCipher note, so
missions and automatic replies receive them with the note. The free text
keeps its 1,000-character limit.

The AI may propose a note change, but it never sees the current note;
nothing is saved without the owner's Save. A global shortcut (dependency
`tauri-plugin-global-shortcut`, approved by the owner) only shows the
Assistant page.

Step 5 of ADR-0039 adds `/send`: one message, written by the owner, to one
existing chat or group.
- It shows a preview and needs Confirm.
- After Confirm it is held 10 s with Cancel, then sent verbatim without
  "WALL-E:" through the Chats page send path.
- The automation gate, the chat-account check and the shared rate limits
  apply, checked again at send time.
- A per-message key prevents double sending.
- No AI provider is involved.

`/auto` changes a chat's mode and the auto-reply switches through the same
IPC as the pages; the group ownership or administration check stays there.

`/tasks` can turn a task on or off, run it, or delete it. Deletion is
destructive: Yes works only after 3 s.

Every chat command is recorded in the SQLCipher `audit_events` table. A row
holds the command, risk, IDs, result and time, never texts. Rows are kept
30 days and shown on the Assistant's History tab.
