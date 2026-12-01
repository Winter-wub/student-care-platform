-- Assistant Module: the Staff member's conversations with the model, what
-- each model call cost, and who accepted the notice.
--
-- A conversation belongs to one Staff member; nobody else reads it.
-- `steps` counts model calls since the last question and is the
-- compare-and-set that keeps one step running at a time. Conversations
-- and their messages are deleted after `assistant.retention_days`
-- (the daily `assistant.prune` Job); `assistant_call` keeps no text, only
-- counts and cost, for the monthly cap and the usage page.
CREATE TABLE assistant_conversation (
    id TEXT NOT NULL PRIMARY KEY,
    staff_id TEXT NOT NULL,
    title TEXT NOT NULL,
    steps INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX assistant_conversation_staff ON assistant_conversation (staff_id, updated_at);

-- One message: the Staff member's question (`user`), the model's answer
-- or tool calls (`assistant`, `tool_calls` the JSON array it asked for),
-- or a tool's result (`tool`, the JSON the model read; `note` the line
-- Staff see, e.g. "ค้นคู่มือ: นำเข้า").
CREATE TABLE assistant_message (
    id TEXT NOT NULL PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES assistant_conversation (id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'tool')),
    content TEXT NOT NULL,
    tool_calls TEXT,
    tool_call_id TEXT,
    note TEXT,
    created_at INTEGER NOT NULL,
    UNIQUE (conversation_id, seq)
);

CREATE TABLE assistant_call (
    id TEXT NOT NULL PRIMARY KEY,
    staff_id TEXT NOT NULL,
    at INTEGER NOT NULL,
    model TEXT NOT NULL,
    ok INTEGER NOT NULL,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cost_micro_usd INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX assistant_call_at ON assistant_call (at);

CREATE TABLE assistant_notice (
    staff_id TEXT NOT NULL PRIMARY KEY,
    version INTEGER NOT NULL,
    accepted_at INTEGER NOT NULL
);
