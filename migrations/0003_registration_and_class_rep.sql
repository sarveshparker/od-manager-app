-- Self sign-up with admin approval; class representatives; CR recommendations.
ALTER TABLE users ADD COLUMN approval_status TEXT NOT NULL DEFAULT 'approved'
    CHECK (approval_status IN ('pending','approved','rejected'));

ALTER TABLE students ADD COLUMN is_cr INTEGER NOT NULL DEFAULT 0;

CREATE TABLE recommendations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    request_id INTEGER NOT NULL REFERENCES od_requests(id) ON DELETE CASCADE,
    cr_user_id INTEGER NOT NULL REFERENCES users(id),
    verdict TEXT NOT NULL CHECK (verdict IN ('recommend','not_recommend')),
    comment TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (request_id, cr_user_id)
);
CREATE INDEX idx_recommendations_request ON recommendations(request_id);
