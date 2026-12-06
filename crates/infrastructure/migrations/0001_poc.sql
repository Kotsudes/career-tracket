CREATE TABLE probe (
    id INTEGER PRIMARY KEY,
    value TEXT NOT NULL CHECK(length(value) > 0)
);
CREATE TABLE probe_child (
    id INTEGER PRIMARY KEY,
    probe_id INTEGER NOT NULL REFERENCES probe(id) ON DELETE RESTRICT
);
CREATE TABLE poc_reminders (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    due_at INTEGER NOT NULL,
    delivered INTEGER NOT NULL DEFAULT 0 CHECK(delivered IN (0, 1))
);
