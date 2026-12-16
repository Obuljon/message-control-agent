# ADR-0043: The Assistant answers from a built-in user guide

- Status: accepted (owner decision, 2026-12-14)
- Date: 2026-12-14
- Extends: ADR-0038 (task assistant), ADR-0039 (chat commands)

## Context

The owner wants the Assistant chat to know the whole program: when a user
asks how to do something, it shows the exact steps; when the user asks it to
do the thing, it does it with the existing commands. Users should not need
long prompts, and each AI request should stay small.

Until now the AI prompt held only the task-form rules (ADR-0038 point 6) and
"answer questions about WALL-E from this guide only", so it could not explain
pages, settings or accounts, and every prompt carried the full task rules.

## Decision

1. **One guide, three languages.** `apps/desktop/src-tauri/guide/{en,uz,ru}.md`
   hold one section per topic (`## <id>: <title>`), written with the exact
   page and button names of each UI language. 18 topics: getting started,
   Telegram, MAX, chats, chat AI modes, AI connections, automatic replies,
   decisions, answer list and "About me", notes and aliases, tasks,
   check-ins, conversations, the Assistant itself, pause and emergency stop,
   settings, status and history, privacy. The files are compiled into the
   app (`include_str!`).
2. **Local selection, no AI.** `assistant/guide.rs` keeps, per topic, the
   pages and commands it explains and weighted word stems in the three
   languages. For each owner message Rust scores the topics and picks at
   most two (an exact topic ID wins). No embedding model or network call.
3. **Small prompt.**
   - Always: a short base guide (identity, reply format, how to answer from
     the guide, note rule, language, untrusted files) and, unless a form is
     being filled, one line of topic titles.
   - The picked sections, in the UI language, inside `<guide>` tags, with
     the topic's canonical commands.
   - The task-form rules and the drafts/groups/tasks state only when the
     message may be about tasks: an open draft, a time in the message, a
     follow-up call, an attachment, a task topic, or no topic matched (the
     old behaviour).
4. **Explain and do.**
   - How-to questions: type `explain`, short numbered steps from the
     sections only; no invented pages or features; otherwise point to `/help`.
   - "Do it for me": the AI explains what will happen and puts the exact
     command in the quick-reply suggestions. Rust drops suggested commands
     that are not in the registry or look like secrets. Tapping one runs the
     normal command path, so the risk levels and confirmations of ADR-0039
     apply unchanged; tasks are still filled in through drafts and Create.
5. **Without AI.** `/help <topic or question>` shows the matching sections
   as they are; with no AI connection, a plain question still gets the
   matching sections before the "no AI" notice.
6. **Kept in sync by tests.** Every topic has a section in all three files
   (100–1,200 characters each), every `/command` written in a guide exists,
   every registry command and every page of `navigation.ts` (except
   Developer Tools) belongs to a topic, and sample questions in Uzbek,
   Russian and English pick the expected topic.

## Consequences

- The Assistant can explain the whole app and hand over the right command in
  one tap, with no new write path and no new permissions.
- A how-to prompt is about the size of the old prompt but now carries the
  relevant guide; a prompt about tasks grows by the short guide rules and
  the topic list (about 1,000 characters).
- A new page or command fails the tests until the guide covers it; guide
  text is edited like any document.
- Word-stem matching can miss unusual phrasing; then the AI still has the
  topic list and suggests `/help`.

## Revisit when

The guide grows past what keyword matching handles well, or the owner wants
"open this page" buttons in answers.

## Amendment 1 (owner report, 2026-12-14): "write to X" sends now

The owner said "Jamshid Jo'raga ... yozib yubor"; the AI turned it into a
task in notification mode and the message arrived about 11 hours later.

- New reply type `send` (`{"person", "text"}`): for a message to send now
  (no later time, no repeat, no checking). The rule is in the base prompt,
  so it is present even when the task rules are left out.
- Rust finds the chat and shows the same card as `/send` (ADR-0039
  amendment 1 A) with the exact AI-written text; the "WALL-E:" marker
  follows the auto-reply setting. Confirm → 10 s hold with Cancel → sent.
  Ambiguous names give the usual choice; paused automation blocks it.
- The task rules now say that `notification` is a desktop reminder for the
  owner only and never messages other people, and that a task is made only
  for later, repeated or checked work.
- If the AI does not know what to write, it asks first.
