# ADR-0029: The owner's answer list as knowledge for automatic replies

- Status: proposed (owner chose the behaviour on 2026-12-12; review pending)
- Date: 2026-12-12
- Extends: ADR-0027 (automatic replies), ADR-0028 (owner decisions)

## Context

The owner is often asked the same questions (prices, address, hours) and
wants automatic replies to answer them with the owner's standard answers.
Asked how the answers should be used, the owner chose "knowledge for the AI"
over sending the stored text word for word, and chose to use the list in
Telegram automatic replies only.

## Decision

1. **Data.** An ordered list of `{question, answer}` items written by the
   owner, stored in the AI settings file (`answers`) next to connections and
   Telegram AI access. Limits: 100 items, question ≤ 300 characters,
   answer ≤ 1,500 characters, the whole list ≤ 20,000 characters. Values are
   trimmed; control characters other than newlines are rejected; a save
   replaces the whole list or nothing.
2. **Use.** When an automatic reply is prepared (ADR-0027), a section with the
   list is appended to the system prompt, after the reply or decision
   instructions. It tells the AI to base a reply on a matching answer, keep
   its facts exactly, write in the conversation's language, not invent facts
   and not change any other rule. An empty list leaves the prompt unchanged.
3. **No new permissions.** The list does not decide who is answered, when or
   how often: owner opt-in, Auto mode, one-to-one chats, the automation gate,
   the delay, rate limits, the `WALL-E:` marker and owner decisions
   (ADR-0028) all apply unchanged. It is not used for suggestions, the
   playground or decisions' final replies.
4. **Data sent to providers.** The list is sent to the configured AI
   provider with every automatic-reply request. The owner writes it knowing
   that; the UI says the list is used by automatic replies. It never contains
   credentials by design, but it is the owner's text and is not scanned.
5. **IPC.** `get_ai_answers` and `set_ai_answers` (whole-list replace,
   validated in Rust; the stored, trimmed list is returned).

## Consequences

- Answers stay consistent across chats without the owner typing them.
- The AI may still phrase an answer imperfectly; facts are kept by
  instruction, not by verbatim sending. A verbatim mode can be added later
  as a per-item option if the owner needs it.
- Every automatic-reply request grows by up to 20,000 characters; with the
  24,000-character chat context and the decision prompt the request stays
  under the adapter's 64,000-character limit.
- The settings file is not encrypted with SQLCipher; like decision rules, the
  list is owner configuration, not message content.
