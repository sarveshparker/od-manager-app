-- PostgreSQL schema (Supabase). Timestamps are stored as 'YYYY-MM-DD HH:MM:SS' UTC text.
CREATE TABLE users (
    id BIGSERIAL PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('student','advisor','hod','admin')),
    department_id BIGINT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TEXT NOT NULL DEFAULT (to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS'))
);
CREATE INDEX idx_users_role ON users(role);
CREATE INDEX idx_users_department ON users(department_id);

CREATE TABLE departments (
    id BIGSERIAL PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    hod_user_id BIGINT REFERENCES users(id) ON DELETE SET NULL
);

ALTER TABLE users ADD CONSTRAINT users_department_fk
    FOREIGN KEY (department_id) REFERENCES departments(id) ON DELETE SET NULL;

CREATE TABLE students (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
    roll_no TEXT NOT NULL UNIQUE,
    department_id BIGINT NOT NULL REFERENCES departments(id),
    year BIGINT NOT NULL CHECK (year BETWEEN 1 AND 6),
    section TEXT NOT NULL DEFAULT '',
    advisor_user_id BIGINT REFERENCES users(id) ON DELETE SET NULL
);
CREATE INDEX idx_students_advisor ON students(advisor_user_id);
CREATE INDEX idx_students_department ON students(department_id);
