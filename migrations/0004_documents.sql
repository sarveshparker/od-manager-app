-- Proof files live in the database, so they survive restarts on hosts without a disk.
-- od_requests.document_path holds the random stored name used as the key here.
CREATE TABLE documents (
    name TEXT PRIMARY KEY,
    data BYTEA NOT NULL
);
