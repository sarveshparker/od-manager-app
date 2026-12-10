-- Self sign-up with admin approval; class representatives; CR recommendations.
ALTER TABLE users ADD COLUMN approval_status TEXT NOT NULL DEFAULT 'approved'
    CHECK (approval_status IN ('pending','approved','rejected'));

ALTER TABLE students ADD COLUMN is_cr BOOLEAN NOT NULL DEFAULT FALSE;

CREATE TABLE recommendations (
    id BIGSERIAL PRIMARY KEY,
    request_id BIGINT NOT NULL REFERENCES od_requests(id) ON DELETE CASCADE,
    cr_user_id BIGINT NOT NULL REFERENCES users(id),
    verdict TEXT NOT NULL CHECK (verdict IN ('recommend','not_recommend')),
    comment TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS')),
    UNIQUE (request_id, cr_user_id)
);
CREATE INDEX idx_recommendations_request ON recommendations(request_id);
