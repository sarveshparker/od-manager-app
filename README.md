# OD Manager

Web app for a college to manage On-Duty (OD) permission requests. Rust (Axum + Tokio), SQLite (SQLx),
server-rendered Tera templates with Bootstrap 5.

Workflow: Student submits → Class Advisor approves → HOD approves → **Approved**.
Any pending step can be rejected (comment required). A student can cancel only while the request is
still *Pending Advisor*.

## Setup

Requires a stable Rust toolchain (<https://rustup.rs>).

```bash
cp .env.example .env        # adjust if needed; .env is git-ignored
cargo run --bin seed        # creates ./data/od.db, runs migrations, inserts demo data
cargo run                   # http://127.0.0.1:3000
```

### Environment variables (`.env`)

| Variable | Default | Meaning |
|---|---|---|
| `DATABASE_URL` | `sqlite://./data/od.db` | SQLite file (created automatically) |
| `BIND_ADDR` | `127.0.0.1:3000` | Listen address |
| `UPLOAD_DIR` | `./uploads` | Where proof documents are stored (never served directly) |
| `PRODUCTION` | `false` | `true` adds the `Secure` flag to the session cookie (use behind HTTPS) |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | empty | Optional. With no `SMTP_HOST`, emails are written to the log instead of sent |
| `RUST_LOG` | `info,od_manager=debug` | Log filter |

### Migrations

Versioned SQL files live in `./migrations` and are applied automatically on server start and by the seed
binary (`sqlx::migrate!`). To apply them without starting the server, run `cargo run --bin seed`.

### Tests and quality checks

```bash
cargo test                              # unit tests (domain rules) + integration tests (in-memory router, temp SQLite DB)
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Test accounts (created by `cargo run --bin seed`)

| Role | Email | Password |
|---|---|---|
| Admin | `admin@college.test` | `Admin@123` |
| HOD, Computer Science | `hod.cse@college.test` | `Staff@123` |
| HOD, Electronics | `hod.ece@college.test` | `Staff@123` |
| Advisor, Computer Science | `advisor.cse@college.test` | `Staff@123` |
| Advisor, Electronics | `advisor.ece@college.test` | `Staff@123` |
| Students 1–5 (CSE, advisor.cse) | `student1@college.test` … `student5@college.test` | `Student@123` |
| Students 6–10 (ECE, advisor.ece) | `student6@college.test` … `student10@college.test` | `Student@123` |

These are demo credentials only. Do not seed a production database.

## CSV student import

Admin → Students → Import CSV. Columns: `name,email,roll_no,department,year` (required) and
`section,advisor_email` (optional). A preview shows every row with its errors; only valid rows are imported
on confirmation. A random initial password is generated per student and shown once on the result page.

## Layout

```
src/domain        business rules, no web/DB deps (dates, overlap, 10-day limit, documents, transitions, access)
src/models.rs     row types, enums stored as TEXT
src/repositories  parameterized SQLx queries (+ transactional decide/create)
src/handlers      thin axum handlers per role
src/auth.rs       argon2, session user extractor, CSRF middleware, flash messages
src/templates.rs  Tera setup (templates/ are embedded in the binary; .html is auto-escaped)
src/seed.rs       demo data, used by src/bin/seed.rs
migrations/       numbered SQLx migrations
tests/            integration tests
```

## Security notes

* Passwords: argon2id. Sessions: `tower-sessions` in SQLite; cookie is HttpOnly, SameSite=Lax, Secure when `PRODUCTION=true`; session id is cycled on login.
* CSRF: a session-bound token checked by middleware on every non-GET request (hidden `csrf_token` field, or `X-CSRF-Token` header). Multipart forms carry the token in the form's action query string because their bodies are not buffered.
* Login is rate limited per IP (burst of 5, one more attempt every 12 s) with `tower_governor`. Behind a reverse proxy the peer IP is the proxy's; adapt the key extractor in `src/app.rs` if you need `X-Forwarded-For`.
* Records a user may not see return 404. Wrong role returns 403.
* Uploads: PDF/JPG/PNG only, ≤ 5 MB, content signature checked, stored under random names in `UPLOAD_DIR` and served only through `/requests/{id}/document` after an access check.
* SQL: only parameterized SQLx queries (SQLx 0.9 also rejects runtime-built SQL strings).
