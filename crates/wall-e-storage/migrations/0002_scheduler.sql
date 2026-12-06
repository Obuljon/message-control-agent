CREATE TABLE scheduled_tasks (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    schedule_json TEXT NOT NULL,
    action_json TEXT NOT NULL,
    state TEXT NOT NULL,
    timezone TEXT NOT NULL,
    next_due_at TEXT,
    revision INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX scheduled_tasks_due_idx
    ON scheduled_tasks(state, next_due_at);

CREATE TABLE scheduled_task_runs (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL,
    scheduled_at TEXT NOT NULL,
    started_at TEXT NOT NULL,
    completed_at TEXT,
    state TEXT NOT NULL,
    error TEXT,
    UNIQUE(task_id, scheduled_at),
    FOREIGN KEY (task_id) REFERENCES scheduled_tasks(id) ON DELETE CASCADE
);

CREATE INDEX scheduled_task_runs_history_idx
    ON scheduled_task_runs(task_id, scheduled_at DESC);
