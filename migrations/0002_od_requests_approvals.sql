CREATE TABLE od_requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
    od_type TEXT NOT NULL CHECK (od_type IN ('event','competition','sports','workshop','placement','other')),
    event_name TEXT,
    reason TEXT NOT NULL,
    from_date TEXT NOT NULL,
    to_date TEXT NOT NULL,
    document_path TEXT,
    status TEXT NOT NULL CHECK (status IN ('pending_advisor','pending_hod','approved','rejected','cancelled')),
    current_approver_role TEXT CHECK (current_approver_role IN ('advisor','hod')),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_od_requests_student ON od_requests(student_id);
CREATE INDEX idx_od_requests_status ON od_requests(status);
CREATE INDEX idx_od_requests_from_date ON od_requests(from_date);
CREATE INDEX idx_od_requests_to_date ON od_requests(to_date);

CREATE TABLE approvals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    request_id INTEGER NOT NULL REFERENCES od_requests(id) ON DELETE CASCADE,
    approver_user_id INTEGER NOT NULL REFERENCES users(id),
    action TEXT NOT NULL CHECK (action IN ('approve','reject','cancel')),
    comment TEXT NOT NULL DEFAULT '',
    acted_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_approvals_request ON approvals(request_id);
CREATE INDEX idx_approvals_approver ON approvals(approver_user_id);
