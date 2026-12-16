-- The owner's short note about the person in a chat, given to the AI with
-- automatic replies (ADR-0030). Personal data about a third party, so it is
-- kept under the SQLCipher boundary. One row per chat; removed with its chat
-- or account.
CREATE TABLE chat_ai_notes (
    account_id TEXT NOT NULL,
    chat_id TEXT PRIMARY KEY NOT NULL,
    note TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);
