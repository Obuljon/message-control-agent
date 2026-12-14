# ADR-0039: Controlling WALL-E from the Assistant chat — command registry and risk levels

- Status: proposed (owner decision, 2026-12-13; amendment 1 by the owner the
  same day; review pending). Steps 1 to 5 are implemented (2026-12-13/14),
  with the parts of step 5 listed under "Not done" below still open.
  Dependency `tauri-plugin-global-shortcut` 2 approved by the owner on
  2026-12-14. The owner confirmed the `/send` defaults on 2026-12-14:
  verbatim text goes without "WALL-E:", and a confirmed message is held
  10 s with Cancel.
  The owner confirmed (2026-12-13) that `/pause` acts without confirmation.
- Date: 2026-12-13
- Extends: ADR-0038 (task assistant chat)
- Related: ADR-0019, ADR-0026/0027/0032/0035, ADR-0028, ADR-0034, ADR-0036,
  ADR-0037

## Context

ADR-0038 lets the owner fill in task forms by chatting. The owner wants every
control of WALL-E to be reachable from the same chat, so that any user can run
the whole program by talking to it, and wants a short command at the start of
a message to say which form the conversation is about.

`#` is already used: owner-decision codes (`#D…`, ADR-0028) and Telegram
hashtags. Commands therefore start with `/`, the convention users know from
Telegram bots and other chat tools.

## Decision

1. **Command registry.** One registry in the desktop composition layer
   describes every chat-controllable operation. Each entry has:
   - `name` (canonical English, e.g. `task`) and localized aliases
     (uz/ru, e.g. `/vazifa`, `/задача`) and descriptions;
   - `form`: the field schema (the same structs the pages use);
   - `validate`: the existing `wall-e-core`/IPC validation;
   - `execute`: a call to the **existing IPC command** — the chat never gets
     its own write path;
   - `risk`: one of the levels in point 3;
   - `needs_ai`: whether the command needs an AI connection at all.
   Pages and chat share the same commands; adding a page action means adding
   a registry entry or it is not reachable from chat.
2. **Commands (initial set).**

   | Command | Does | Risk |
   |---|---|---|
   | `/help` | lists commands, examples | read |
   | `/status` | automation gate, AI connections busy/cooldown, open rounds and missions, who has not answered today | read |
   | `/task` | new scheduled task; picks type with the user (check-in ADR-0037, notification, AI prompt) | people |
   | `/mission` | conversation task with one person (ADR-0034) | people |
   | `/tasks` | list, enable/disable, run now, edit (opens `/task` with the draft), delete | reversible / people / destructive |
   | `/report` | results of check-in rounds and missions | read |
   | `/auto` | AI mode of a chat: Off / Suggest / Auto; reply-to-everyone switch (ADR-0035) | people |
   | `/note` | note about a person (ADR-0030) | reversible |
   | `/answers` | owner answer list (ADR-0029) | reversible |
   | `/ai` | list connections, reorder, capacity (ADR-0036), test; **keys are entered only in the secure form** | reversible / secret |
   | `/pause`, `/resume` | automation gate | reversible |
   | `/stop` | emergency stop (latched) | local |
   | `/settings` | language, theme, marker, delays, rate limits | reversible / people |
   | `/accounts` | messenger accounts state; login opens the secure flow | secret |

3. **Risk levels and confirmation.**
   - **read** — runs immediately, no confirmation.
   - **reversible** — one inline confirmation ("Pause automation? [Yes]
     [No]") showing the before → after value.
   - **people** (anything that can message other people or widen who is
     answered) — full report card as in ADR-0038 point 5, then
     **[Confirm] / [Cancel]**; any edit invalidates the report.
   - **destructive** (delete task, delete round history, remove connection)
     — report plus typing the object's name or pressing a red button after
     a 3 s delay.
   - **secret** (API keys, Telegram phone code/password/QR) — never typed in
     chat. The command opens the existing protected form or login flow; the
     values never enter the chat transcript or any AI prompt. If a message
     looks like a key (provider key patterns, long random tokens) it is
     blocked before sending to AI and the user is told to use the form.
   - **local** — handled entirely in Rust (point 5).
   A confirmation is valid only for the exact draft it was shown for and
   expires after 10 minutes.
4. **Parsing and intent.**
   - A message starting with `/` is parsed in Rust: command name or alias,
     then the rest as free text for the form. Typing `/` opens an
     autocomplete list filtered as the user types; arrow keys and Enter pick.
   - Unknown command → "no such command", nearest suggestions, no AI call.
   - Messages without a command still work: the AI may propose a command
     (`{"command":"task", "patch":{…}}`), shown to the user as a chip
     ("→ /task") before any form opens. The AI can only propose commands from
     the registry; the risk level always comes from the registry, never from
     the AI.
   - One active form per conversation; starting another command asks whether
     to keep the current draft aside or discard it.
5. **Works without AI.** `/help`, `/status`, `/pause`, `/resume`, `/stop`,
   `/tasks`, `/report` run without any AI connection. `/stop` and `/pause`
   bypass the AI pool queue and act at once, even when all connections are
   busy or failing. Form commands without AI fall back to a step-by-step
   form in the chat (field by field with buttons), so the program stays
   usable with no AI configured.
6. **What the AI sees.** The fixed guide (ADR-0038 point 6) plus the
   registry's names, descriptions and field schemas — not their executors,
   and no secrets. Results of read commands shown to the user are not sent to
   the AI unless the user then asks a question about them, and then only the
   shown summary.
7. **Audit.** Every executed command (name, risk, target IDs, result, time;
   no message texts or secrets) is kept in the existing protected database for
   30 days and shown on a "History" tab, so the owner can see what was done
   from chat.

## Consequences

- The whole program can be used from one chat window; pages remain for
  people who prefer them and for secure input.
- Explicit commands make routing deterministic, cheaper (no AI call to guess
  intent) and testable.
- The risk table is the single place that decides how careful each action
  is; a new feature must declare its risk to be added.
- Some actions stay outside chat by design (secrets), which costs one extra
  click.

## Tests (offline)

- `/` shows the list; `/vaz` filters to `/vazifa` (= `/task`).
- Unknown `/xyz` → suggestions, no AI call.
- `/pause` with all AI connections busy → gate paused immediately.
- `/stop` with no AI configured → emergency stop latched.
- `/auto` on a chat → report card; Confirm toggles via the existing IPC;
  editing after the report → new report required.
- `/tasks delete` → requires name or delayed red button; audit row written.
- Message containing an API-key-like string → not sent to AI, user told to
  use the form; nothing stored in transcript.
- AI proposes a command not in the registry → rejected.
- AI proposes `/auto` with risk "read" → risk taken from registry (people).
- Confirmation older than 10 minutes → rejected, new report shown.
- No AI connection: `/task` runs as a step-by-step form and creates a valid
  task after Confirm.

## Amendment 1 (owner, 2026-12-13): `/send`, notes about people, convenience

### A. `/send` — one message to one chat on the owner's command

- Aliases `/yubor`, `/отправить`. Risk level **people**.
- **Recipient** is resolved by Rust from existing chats only (`@` picker or
  name lookup); several matches always produce a choice card (name,
  username, last message time). Groups are allowed and marked "GROUP" in the
  card. One recipient per command; several people → `/task` (check-in).
- **Text.** "…deb yoz" / quoted text → sent verbatim. "…eslat / ayt" → the
  AI writes it. Either way the preview shows the exact final text; after
  [Send] nothing can change it. Editing the text produces a new preview.
- **Marker.** Verbatim owner text is sent **without** "WALL-E:"; AI-written
  text gets the marker per the existing setting. (Default chosen by the
  assistant pending owner confirmation.)
- **Undo.** The send is held for **10 s** with a [Cancel] button (default,
  pending owner confirmation; configurable 0–30 s). After sending, "delete
  for both" is offered while Telegram allows it, with a note that the person
  may already have seen it.
- **Exactly once.** Each confirmation carries an idempotency key; double
  clicks and retries cannot send twice.
- **Real status.** "Delivered" is shown only after TDLib reports the send
  succeeded; failures show the reason and [Retry] (same key).
- **Later.** "ertaga 9 da yubor" turns the command into a one-time scheduled
  task (visible on Tasks) with the same preview and confirmation.
- Shared rate limits (ADR-0027) and the automation gate apply.

### B. Notes about people from chat

- `/note @Aziz` shows the current note (ADR-0030); `/note @Aziz + text`
  appends; `/note @Aziz = text` replaces; `/note @Aziz -` deletes (with
  confirmation). Every change shows **before → after** and needs [Save].
- Natural phrasing works too ("Aziz dizayner, unga siz deb murojaat qil");
  the AI proposes the note change, the owner saves it.
- **Structured part** (optional fields next to free text): how to address
  (siz/sen), language, relationship (friend/colleague/client), birthday,
  role. Free text stays ≤ 1,000 characters; structured fields are separate.
- `/note @Aziz draft` uses the existing `draft_telegram_chat_ai_note` to
  suggest a note from recent history; nothing is saved without [Save].
- Sensitive categories (health, religion, politics, finances, etc.) are not
  suggested by the AI; if the owner types them, a warning explains that the
  note is sent to the AI provider with every automatic reply in that chat.
- Storage unchanged: SQLCipher `chat_ai_notes`, removed with the chat.

### C. Convenience features (owner-approved)

1. **`@` people picker** in the Assistant input: live list of chats and
   groups (name, username, last message time); picking inserts a resolved
   chip, so no later ambiguity.
2. **Aliases and last choice.** `/alias boss = @Sardor`; the last person
   chosen for a name is offered first next time (still shown, never silent).
3. **Conversation context.** "unga ham", "o'sha guruhga", "xuddi shuni
   Valiga" resolve to the last referenced entity and are shown as a chip
   the owner can change before confirming.
4. **Deterministic Uzbek/Russian/English time parser** in Rust: ertaga,
   indinga, weekday names, "2 soatdan keyin", "har ish kuni 9 da",
   "oy oxirida", 24h and "kechki 7" forms; ambiguous input asks. Works
   without AI; covered by table tests.
5. **Quick open:** global shortcut (default Ctrl+Space, configurable) and
   tray item open a compact Assistant panel (Tauri global-shortcut plugin).

## Implementation order

1. Registry + parser + autocomplete + read commands (`/help`, `/status`,
   `/tasks`, `/report`) and `/pause` `/resume` `/stop`.
2. Reversible commands with inline confirmation (`/note`, `/answers`,
   `/settings`, `/ai` without keys).
3. `@` picker, aliases, time parser, quick-open shortcut.
4. `/note` with before/after and structured fields.
5. People-risk commands through the ADR-0038 form loop (`/send`, `/task`,
   `/mission`, `/auto`), then destructive actions and audit history.

## Implementation status (step 1, 2026-12-13)

- **Registry and parser:** `apps/desktop/src-tauri/src/assistant/commands.rs`.
  Every command of point 2 is listed with its uz/ru aliases, descriptions in
  three languages, `risk`, `needs_ai` and a readiness:
  - `now`: runs in Rust;
  - `form`: goes to the ADR-0038 form chat;
  - `page`: listed, and the chat points to the page until a later step.

  `form` and `validate` are not per-entry yet; `/task` and `/mission` reuse
  the ADR-0038 drafts and their validation.
- **Execution:** `/pause`, `/resume` and `/stop` call the existing IPC
  functions (`pause_automation`, `resume_automation`, `emergency_stop`),
  the same ones the tray menu calls. These three now also emit a
  `runtime-status` event, so the header is current after a change from the
  chat or the tray.
- **Clarification of points 3 and 5.**
  - `/pause` and `/stop` act at once with no confirmation, because they only
    make WALL-E send less.
  - `/resume` makes WALL-E send again, so it shows the inline Yes/No
    confirmation of point 3 (paused → running). The confirmation is valid
    for 10 minutes; Start over clears it. New IPC: `assistant_confirm`.
  - The frontend lets messages that start with `/` through while the AI is
    still working, and Rust handles them before the busy check.
- **Read commands:**
  - `/help` lists the commands.
  - `/status` shows the automation gate, each enabled AI connection with
    busy/capacity and cooldown, enabled tasks, open check-in rounds, the
    people who have not answered today's open rounds, and active or paused
    missions.
  - `/tasks` lists up to 30 tasks with their state and next run.
  - `/report` shows the latest 10 rounds and 10 missions.

  The commands, their results, unknown commands and page-only replies are not
  added to the AI turns (point 6).
- **Unknown commands:** "no such command" with up to three nearest commands
  (prefix or edit distance ≤ 2), and no AI call.
- **Autocomplete:** new IPC `assistant_commands(language)`; the list is
  filtered in the window by name or alias. Arrow keys move, Enter or Tab
  picks, Escape closes, and Enter on an exact name sends.
- **`/task`, `/mission`:** the rest of the message goes to the ADR-0038 chat
  (for `/mission` with a one-line note that it is a conversation task), so
  creation still needs the final report and the owner's Create. With no
  text, Rust asks for a description. The step-by-step form without AI
  (point 5) is not implemented yet.
- **Secret-looking messages:** checked before parsing or any AI call. The
  check catches:
  - provider key prefixes (`sk-`, `AIza`, `gsk_`, `xai-`, `hf_`, `ghp_` …);
  - Telegram bot tokens;
  - mixed letter-and-digit runs of 32 or more characters, such as API
    hashes.

  The message is neither shown nor kept in the transcript, and the owner is
  told to use the protected form.
- **Not yet:**
  - step 3;
  - AI-proposed command chips;
  - "keep the draft aside" when switching commands;
  - destructive confirmations;
  - the audit History tab (point 7).

## Implementation status (step 2, 2026-12-13)

- **Where:** `/note`, `/answers`, `/ai` and `/settings` now run in Rust
  (`apps/desktop/src-tauri/src/assistant/control.rs`). Sub-commands are
  parsed without AI in `commands.rs`; the words are in uz, ru and en, and
  Uzbek apostrophes are folded.
- **How a change runs:** reading runs at once. Every change shows one inline
  confirmation with the before → after values. Yes applies exactly the
  stored change through the existing IPC function. Before applying, the
  stored "before" value is read again; if it changed elsewhere in the
  meantime, nothing is applied and the owner is told.
- **`/note <name>`** shows the ADR-0030 note. `/note <name>: <text>`
  replaces it and `/note <name>: -` removes it.
  - The name is matched against the titles of one-to-one Telegram chats:
    exact first, otherwise all words contained.
  - When several chats match, they are listed with one-tap suggestions.
  - Uses `get_/set_telegram_chat_ai_note`.
- **`/answers`** lists the ADR-0029 list, `/answers add <q> = <a>` adds an
  entry and `/answers remove <n>` removes one. The new list is validated
  with the same `validate_answers` before it is shown. Uses `set_ai_answers`.
- **`/ai`** lists the connections in order, with state, capacity and
  health.
  - `/ai on|off|up|down <n>` and `/ai capacity <n> <1-8>` ask for
    confirmation and then use `update_ai_connection` (with an empty key, so
    the stored key is kept) or `move_ai_connection`.
  - `/ai test <n>` runs `test_ai_connection` at once, like the page button.
  - `/ai key` and `/ai add` point to the protected form (risk "secret").
- **`/settings`** shows the current values.
  - Notifications, tray and autostart use `set_runtime_settings` and
    `set_autostart`, then send a `runtime-settings` event so the Settings
    page refreshes.
  - The auto-reply marker and delay use `set_telegram_auto_reply`.
    Turning the marker off is shown with risk "people", because recipients
    no longer see that AI wrote the reply.
  - Language and theme live in the window: after Yes, Rust returns a
    one-time `client_action` and the window applies it.
  - Rate limits are fixed and cannot be changed from chat.
- **The confirmation card** carries the risk from the registry or the
  change, never from the AI. The window highlights risk "people".

## Implementation status (step 3, 2026-12-13)

- **Time parser:** `assistant/when.rs`, deterministic, no AI, uz/ru/en.
  - **One-time phrases:** ertaga/завтра/tomorrow, indinga/послезавтра,
    bugun; weekday names with Uzbek endings (jumada, dushanba kuni);
    "N soatdan/daqiqadan keyin", "через N часов/минут", "in N hours";
    oy oxirida / в конце месяца; `25.12`, `2027-01-05`.
  - **Repeating:** har kuni / каждый день / every day (daily); har dushanba /
    по пятницам (weekly); har N soatda / каждые N часа / every hour
    (hourly).
  - **Times:** `HH:MM`, "N da", "в N", "at N", 7pm, tushda/noon, with
    ertalab/kechki/kechasi/утра/вечера/am/pm.
  - **No such repeat:** "har ish kuni" / "по будням" (every working day) is
    returned as not supported, because the scheduler has no such repeat.
  - **Ambiguous hours:** a bare hour from 1 to 7 is a question (07:00 or
    19:00?). 8–11 is read as morning and 12 as noon. A time alone means the
    next such moment.
  - **Use:** the reading of the owner's latest message goes to the
    ADR-0038 prompt as `time_in_latest_message`, and the guide tells the AI
    to use it as is or to ask its question. The step-5 forms without AI
    will use the same parser.
  - **Tests:** table tests with a fixed "now".
- **`@` picker:**
  - Typing `@name` at the end of the input asks Rust (`assistant_people`)
    for up to 8 one-to-one chats with real people (not the owner) and
    groups, with username and last-message time; groups are marked.
  - Picking (`assistant_pick`) is accepted only for an offered chat. Rust
    keeps the pick for this conversation and the input gets a readable
    token (`@username` or `@Name_Surname`). The picked chats show as
    removable chips (`assistant_unpick`); Start over clears them.
  - The AI sees only the token. When a draft's name, a `/note` name or an
    `/alias` target matches a pick, it resolves to that chat with no search
    and no choice card.
  - A group pick never stands for a person and the other way round. In a
    group check-in, a picked person must be a member of that group.
- **Aliases** (`/alias`, `/taxallus`, `/псевдоним`): `/alias`,
  `/alias boss = @Sardor` and `/alias boss -`. The target comes from a pick,
  an alias or a Telegram search for people and administered groups.
  Several matches are listed with a hint to pick with `@`. A change shows
  the before and after values and is applied on Yes; it is refused if the
  aliases changed in the meantime. Aliases resolve names like picks do.
- **Last choice:** when the owner picks in a choice card, that name → chat
  is remembered (up to 200). The next card for the same name lists it
  first; it is never chosen silently.
- **Storage:** aliases and last choices are kept in the AI settings file
  (`ai-connections.json`, field `assistant`), like the ADR-0029 answer
  list. This is a plain file, not SQLCipher; it holds chat IDs and names
  and is never sent to an AI provider.
- **Quick open:** the tray has "Open Assistant", which shows the window and
  opens the Assistant page (`open-page` event).
  - Not done: the global shortcut, because it needs the new dependency
    `tauri-plugin-global-shortcut`, which the owner has not reviewed.
  - Not done: the compact panel.
- **Not yet (C3):** conversation context ("unga ham", "o'sha guruhga")
  is not in the step-3 list and is not implemented.

## Implementation status (global shortcut, 2026-12-14)

- **Dependency:** `tauri-plugin-global-shortcut` 2.4.1 (official Tauri
  plugin; on Linux it uses `global-hotkey` 0.8 with X11), approved by the
  owner. It is registered on the Rust side only: no JS package and no
  window capability.
- **Setting:** `RuntimeSettings.assistant_shortcut`, default `Ctrl+Space`;
  an empty value turns it off. It is stored with the runtime settings
  (serde default, so older files load unchanged).
  - It is validated as a shortcut of at most 64 characters.
  - On change it is re-registered first; if registration fails, the old
    shortcut is restored and the error is shown.
  - It can be changed on the Settings page ("Shortcut that opens the
    assistant") or with `/settings shortcut Ctrl+Shift+A | off`.
- **What it does:** the shortcut and the tray item only show the window on
  the Assistant page and focus the input. They never run a command.
- **Startup:** registration at startup is best effort. A taken shortcut, or
  a session without global shortcuts, leaves only the tray item.
- **Wayland:** on pure Wayland sessions global shortcuts may not work,
  because X11 grabs only reach XWayland windows; the Settings page says so.
- **Not done:** the compact panel. The shortcut opens the normal window on
  the Assistant page.

## Implementation status (step 4, 2026-12-14)

- **Structured fields:** the note keeps its storage (SQLCipher
  `chat_ai_notes`). The fields are stored as English "Key: value" lines
  (Address, Language, Relationship, Birthday, Role) above the free text;
  see `apps/desktop/src-tauri/src/chat_note.rs`.
  - Automatic replies, missions and the pages read the same string as
    before.
  - A note without such lines is plain free text, so older notes are
    unchanged.
  - Free text keeps the 1,000-character limit. Each field is one line of at
    most 60 characters, and Birthday must be `MM-DD`, `DD.MM` or a full
    date.
  - `set_telegram_chat_ai_note` now validates through this module.
- **`/note` forms:**
  - `/note @name` shows the note;
  - `+ text` appends and `= text` replaces the free text (the fields stay);
  - `-` removes the whole note;
  - `draft` uses the existing `draft_telegram_chat_ai_note` (ADR-0034:
    reads the chat's recent history, global AI access required);
  - `<field> <value>` sets a field and `<field> -` clears it. Field words
    exist in uz/ru/en: murojaat/обращение/address, til, munosabat, tug'ilgan,
    lavozim.
  - The step-2 form `name: text` still works.
- **The card:** every change shows before → after and is saved only on
  [Save]. Yes re-checks that the note did not change in the meantime.
  When the result looks sensitive (health, religion, politics, finances,
  sex life, ethnicity; keyword check in three languages), the card warns
  that the note is sent to the AI provider with every automatic reply in
  that chat.
- **Natural phrasing:** a new plan type `note` with `{person, add, address,
  language, relationship, birthday, role}`. The proposal is parsed strictly
  (unknown fields such as IDs are rejected, and it is allowed only with
  type `note`). The AI never sees the current note. The guide forbids
  sensitive categories. Rust resolves the person (picks, aliases, chat
  titles) and shows the same before → after card.
- **Not changed:** the Chats and Tasks page note editors still edit the
  stored text as is, including any field lines.

## Implementation status (step 5, 2026-12-14)

- **`/send`** (`/yubor`, `/отправить`; risk people):
  - forms: `/send @name text`, `/send First Last: text` and
    `/send @name "text"`. The recipient comes only from existing
    one-to-one chats and groups (picks, aliases, then chat titles). Several
    matches give a choice. Groups are marked "GROUP", with a warning that
    everyone in the group sees the message.
  - the card shows the exact text. Yes holds the message for 10 s with
    Cancel; then Rust checks again:
    - the automation gate is open;
    - the text is valid (1–4,096 characters, no control characters);
    - the chat belongs to the account (as on the Chats page);
    - a slot in the shared rate limits (ADR-0027) is reserved.
    Only then is the message sent through the same TDLib send path as the
    Chats page, verbatim and without "WALL-E:".
  - exactly once: every confirmed message has a key, and its state moves
    Held → Sending only once (`assistant/outgoing.rs`). A failure shows the
    reason and Retry with the same key.
  - "Sent" means TDLib accepted the message. Delivery is not confirmed.
  - the conversation's "Start over" and Create keep a held message; only
    its Cancel stops it.
  - a new `/send` waits until the previous one is sent or cancelled.
- **`/auto`** (risk people when it widens, reversible when it narrows):
  - `/auto` shows the switches;
  - `/auto @name` shows a chat's mode;
  - `/auto @name off|suggest|auto` uses the Chats page IPC
    `set_telegram_chat_ai_mode`, which checks group ownership or
    administration again;
  - `/auto replies on|off` and `/auto everyone on|off` change the ADR-0027
    and ADR-0035 switches.
  - The card says what changes and warns when global AI access or
    automatic replies are off. Yes re-checks the old value.
- **`/tasks` actions:** the list is numbered. These act by number or name:
  - `on` (people) and `off` (reversible) call `set_task_state`;
  - `run` (people) calls `run_task_now`;
  - `delete` (destructive) calls `delete_task`.
  Yes refuses when the task changed after the card was shown.
- **Destructive confirmations:** the red button works after 3 s, and Rust
  refuses Yes earlier (point 3, "delayed red button"; typing the name is not
  implemented).
- **History (point 7):** every command run from chat is written to the
  existing SQLCipher table `audit_events`. This covers reads, confirmed,
  declined and expired changes, `/send` results and tasks created from the
  report. Each row has:
  - action `assistant.<command>`;
  - result `done`, `failed`, `cancelled` or `expired`;
  - reason `risk=…; target=<IDs>`.
  No message texts, notes or secrets are written. Rows older than 30 days
  are removed on each write. No migration was needed.

  The Assistant page has a History tab (IPC `assistant_history`, the last
  200 rows). It shows the chat title while that chat still exists.
- **Not done:**
  - `/send` with "…remind/tell" (AI-written text);
  - "later" sending (a time is detected and refused, with a pointer to
    `/task`; a new one-time task type needs its own decision);
  - "delete for both" (the adapter's send does not return the message ID);
  - a configurable hold (fixed at 10 s);
  - a real "delivered" status;
  - typing the name as an alternative to the delayed button;
  - the step-by-step `/task` form without AI;
  - conversation context (amendment C3);
  - the compact panel.
  `/task` and `/mission` keep the ADR-0038 report and Create flow.
