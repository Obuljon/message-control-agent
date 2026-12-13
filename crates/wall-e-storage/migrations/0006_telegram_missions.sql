-- Conversation tasks ("missions", ADR-0034): an AI agent that writes to one
-- person at a scheduled time and continues the conversation about a topic the
-- owner gave. The record holds the owner's goal, the progress log (including
-- texts sent to and summaries about a third party), so it lives under the
-- SQLCipher boundary and is removed with its chat or account.
CREATE TABLE telegram_missions (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    status TEXT NOT NULL,
    data_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE INDEX telegram_missions_chat_idx
    ON telegram_missions(account_id, chat_id, status);
