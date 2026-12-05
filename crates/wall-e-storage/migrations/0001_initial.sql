PRAGMA foreign_keys = ON;

CREATE TABLE accounts (
    id TEXT PRIMARY KEY NOT NULL,
    platform TEXT NOT NULL,
    account_kind TEXT NOT NULL,
    remote_id TEXT NOT NULL,
    credential_ref TEXT,
    state TEXT NOT NULL,
    capabilities_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE (platform, account_kind, remote_id)
);

CREATE TABLE chats (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL,
    remote_chat_id TEXT NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (account_id, remote_chat_id),
    UNIQUE (account_id, id),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE TABLE contacts (
    id TEXT PRIMARY KEY NOT NULL,
    display_name TEXT NOT NULL
);

CREATE TABLE contact_identities (
    contact_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    remote_user_id TEXT NOT NULL,
    PRIMARY KEY (account_id, remote_user_id),
    UNIQUE (contact_id, account_id),
    FOREIGN KEY (contact_id) REFERENCES contacts(id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE TABLE messages (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    remote_message_id TEXT,
    sender_identity TEXT NOT NULL,
    recipient_identity TEXT,
    body TEXT NOT NULL,
    direction TEXT NOT NULL,
    source_timestamp TEXT NOT NULL,
    local_received_at TEXT NOT NULL,
    reply_to_remote_id TEXT,
    origin TEXT NOT NULL,
    delivery_state TEXT NOT NULL,
    UNIQUE (chat_id, remote_message_id),
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE INDEX idx_messages_chat_time ON messages(chat_id, local_received_at, id);

CREATE TABLE consents (
    id TEXT PRIMARY KEY NOT NULL,
    subject_identity TEXT NOT NULL,
    purpose TEXT NOT NULL,
    status TEXT NOT NULL,
    evidence_ref TEXT,
    granted_at TEXT,
    revoked_at TEXT,
    expires_at TEXT
);

CREATE TABLE chat_policies (
    account_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    recipient_id TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 0,
    mode TEXT NOT NULL,
    consent_status TEXT NOT NULL,
    policy_generation INTEGER NOT NULL,
    allowed_operations_json TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (account_id, chat_id, recipient_id),
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE TABLE providers (
    id TEXT PRIMARY KEY NOT NULL,
    provider_type TEXT NOT NULL,
    endpoint TEXT,
    model TEXT,
    credential_ref TEXT,
    limits_json TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE sync_cursors (
    account_id TEXT NOT NULL,
    stream TEXT NOT NULL,
    cursor TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (account_id, stream),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE TABLE inbound_events (
    account_id TEXT NOT NULL,
    remote_event_id TEXT NOT NULL,
    normalized_payload TEXT NOT NULL,
    received_at TEXT NOT NULL,
    PRIMARY KEY (account_id, remote_event_id),
    FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE
);

CREATE TABLE tasks (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    schema_version INTEGER NOT NULL,
    name TEXT NOT NULL,
    definition_json TEXT NOT NULL,
    state TEXT NOT NULL,
    timezone TEXT NOT NULL,
    next_due_at TEXT,
    revision INTEGER NOT NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE TABLE task_runs (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL,
    scheduled_at TEXT NOT NULL,
    state TEXT NOT NULL,
    attempt INTEGER NOT NULL,
    target_snapshot_json TEXT NOT NULL,
    correlation_json TEXT NOT NULL,
    UNIQUE (task_id, scheduled_at),
    FOREIGN KEY (task_id) REFERENCES tasks(id) ON DELETE CASCADE
);

CREATE TABLE outbox (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT NOT NULL,
    chat_id TEXT NOT NULL,
    idempotency_key TEXT NOT NULL UNIQUE,
    payload_json TEXT NOT NULL,
    state TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    available_at TEXT NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE TABLE notifications (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT,
    chat_id TEXT,
    notification_type TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    dedupe_key TEXT NOT NULL UNIQUE,
    state TEXT NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE TABLE ai_runs (
    id TEXT PRIMARY KEY NOT NULL,
    provider_id TEXT,
    account_id TEXT,
    chat_id TEXT,
    input_hash TEXT NOT NULL,
    state TEXT NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY (provider_id) REFERENCES providers(id) ON DELETE SET NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE TABLE audit_events (
    id TEXT PRIMARY KEY NOT NULL,
    account_id TEXT,
    chat_id TEXT,
    action TEXT NOT NULL,
    decision TEXT NOT NULL,
    reason TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (account_id, chat_id) REFERENCES chats(account_id, id) ON DELETE CASCADE
);

CREATE TABLE settings (
    key TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
