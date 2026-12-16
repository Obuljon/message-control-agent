# ADR-0030: Notes about people, extra instructions and no decisive answers in automatic replies

- Status: proposed (owner request, 2026-12-12; review pending)
- Date: 2026-12-12
- Extends: ADR-0027 (automatic replies), ADR-0028 (owner decisions),
  ADR-0029 (answer list)

## Context

The owner wants automatic replies to continue a conversation the way they
would with each friend: from a short note about that person and the last 15
messages, without ever giving a decisive answer. The owner also wants an extra
prompt field for the chatbot.

## Decision

1. **Note about the person.** One note per chat, at most 1,000 characters,
   written on the Chats page ("About this person (for AI)", shown for chats
   in Auto mode). It is personal data about a third party, so it is stored in
   SQLCipher storage (migration `0005_chat_ai_notes.sql`, table
   `chat_ai_notes`), bound to the chat's account and removed with the chat or
   account. An empty note deletes the row. IPC
   `get_telegram_chat_ai_note` / `set_telegram_chat_ai_note` check chat
   access like other chat commands.
2. **Extra instructions.** `AutoReplySettings.custom_prompt`, at most 2,000
   characters, edited on the AI page. It is labelled in the prompt as the
   owner's instructions and information about the owner, used to answer
   questions about the owner without inventing details, and it never
   overrides the rules before it. The AI does not open links in it.
3. **Context.** Automatic replies read the last 15 messages (was 30).
   Suggestions keep 30.
4. **No decisive answers.** Every automatic-reply prompt carries a fixed rule
   after the reply or decision instructions: keep the conversation going but
   do not agree to or refuse plans, meetings, dates or times; do not promise,
   commit, lend, pay, buy, sell or negotiate; do not share personal details.
   Facts from the owner's answer list may be stated. When a decision is
   needed, reply without deciding (the owner will answer personally). With
   owner decisions enabled (ADR-0028) such messages still go to the owner.
5. **Prompt order.** Reply/decision rules → no-decision rule → owner's extra
   instructions → note about the person (never to be quoted or revealed) →
   answer list. Owner text comes after the fixed rules and is marked as such.
6. **Unchanged.** Who is answered, when and how often (opt-in, Auto mode,
   one-to-one chats, automation gate, delay, rate limits, marker) stays as in
   ADR-0027. The note and instructions are not used for suggestions or the
   playground.

## Consequences

- Notes and instructions reach the configured AI provider with each
  automatic reply in that chat; the UI says so next to the note field.
- The no-decision rule is an instruction to the model, not a guarantee; the
  owner-decision flow (ADR-0028) and the reply log remain the safeguards.
- A failure to read the note from protected storage fails the reply (no
  reply is sent) rather than replying without it.
