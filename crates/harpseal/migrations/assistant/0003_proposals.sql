-- Assistant phase P3 (actions): a change the model proposed and only the
-- Staff member's "ยืนยัน" makes. `card` is what the server drew from the
-- action's `prepare` (title, changes, note); `payload` what `apply` gets.
-- `status`: pending until confirmed (done or failed), cancelled, or past
-- `expires_at` (15 minutes). `result` is what Staff read afterwards (JSON:
-- message and link). Deleted with the conversation.
CREATE TABLE assistant_proposal (
    id TEXT NOT NULL PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES assistant_conversation (id) ON DELETE CASCADE,
    staff_id TEXT NOT NULL,
    action TEXT NOT NULL,
    card TEXT NOT NULL,
    payload TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'done', 'failed', 'cancelled')),
    result TEXT,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    decided_at INTEGER
);
CREATE INDEX assistant_proposal_conversation ON assistant_proposal (conversation_id);
