-- Check-in rounds (ADR-0037): one row per run of a check-in task. The record
-- holds third-party personal data (names, user and message IDs, read and
-- answer states, the texts sent and the recipients' answers), so it lives
-- under the SQLCipher boundary and is removed with its task or account.
CREATE TABLE telegram_check_in_rounds (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    status TEXT NOT NULL,
    data_json TEXT NOT NULL,
    started_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    FOREIGN KEY (task_id) REFERENCES scheduled_tasks(id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE INDEX telegram_check_in_rounds_task_idx
    ON telegram_check_in_rounds(task_id, status);
