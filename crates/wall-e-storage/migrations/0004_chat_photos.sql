-- Small Telegram chat profile photos, cached under the SQLCipher boundary.
-- One row per chat; `photo_unique_id` changes when the photo changes, so a
-- stale row is simply replaced. Removed with its chat or account.
CREATE TABLE chat_photos (
    account_id TEXT NOT NULL,
    chat_id TEXT PRIMARY KEY NOT NULL,
    photo_unique_id TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    data BLOB NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);
