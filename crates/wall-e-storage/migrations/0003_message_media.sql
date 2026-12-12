-- Downloaded Telegram photo and audio bytes (ADR-0025, option B). Kept under
-- the SQLCipher boundary instead of TDLib's unencrypted file cache. Rows are
-- removed with their chat or account and evicted least-recently-used once
-- the total cache size exceeds the configured cap.
CREATE TABLE message_media (
    account_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    remote_message_id TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    byte_len INTEGER NOT NULL,
    data BLOB NOT NULL,
    created_at_ms INTEGER NOT NULL,
    last_access_ms INTEGER NOT NULL,
    PRIMARY KEY (chat_id, remote_message_id),
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE INDEX message_media_lru_idx ON message_media(last_access_ms);
