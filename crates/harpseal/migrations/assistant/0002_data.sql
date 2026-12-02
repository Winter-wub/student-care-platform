-- Assistant phase P2 (data tools): what Staff see of a tool step besides
-- its note (`display`: JSON of the table and the link the server draws),
-- and the pseudonyms of a conversation: the model reads `S1`, `S2`, …;
-- the answer Staff read has the Student put back.
ALTER TABLE assistant_message ADD COLUMN display TEXT;

CREATE TABLE assistant_alias (
    conversation_id TEXT NOT NULL REFERENCES assistant_conversation (id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    student_code TEXT NOT NULL,
    name TEXT NOT NULL,
    PRIMARY KEY (conversation_id, alias)
);
