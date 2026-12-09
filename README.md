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
cargo run                   # http://127.0.0.1:3000 (creates ./data/od.db and applies migrations)
```

There are **no built-in accounts**. On a fresh database every page redirects to **/setup**, where you create
the first admin with your own email and password. Do this immediately after the first start: whoever opens
`/setup` first becomes the admin. The page disappears once any account exists.

### Accounts

* **Admin**: created on `/setup`. Then add departments (Admin → Departments).
* **HODs, professors (class advisors) and class representatives** register themselves at **/register** with
  their own email and a password. Their account stays *pending* until an admin approves it under
  Admin → Users → "Waiting for approval" (approving an HOD also fills an empty HOD seat of the department).
  Admins are emailed when someone registers (logged if SMTP is not configured).
* **Students**: created by the admin (Students → New student, or CSV import).
* An admin can make any student a class representative (Students → Make CR).

### Class representative

A CR is a student account that also has a **Class queue**: requests of classmates (same department, year and
section) that are waiting for the advisor. The CR can *recommend* or *not recommend* with a comment. This is
advice shown to the advisor; it does not change the request status, and the advisor and HOD still decide.
CRs cannot recommend their own requests.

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

Versioned SQL files live in `./migrations` and are applied automatically on server start (`sqlx::migrate!`).
`cargo run --bin seed` applies them without starting the server.

### Tests and quality checks

```bash
cargo test                              # unit tests (domain rules) + integration tests (in-memory router, temp SQLite DB)
cargo fmt
cargo clippy --all-targets -- -D warnings
```

### Demo data (optional, for throwaway local testing only)

`cargo run --bin seed -- --demo` creates demo accounts (admin `admin@college.test` / `Admin@123`, HODs and
advisors `hod.cse@`, `hod.ece@`, `advisor.cse@`, `advisor.ece@college.test` / `Staff@123`, students
`student1@`…`student10@college.test` / `Student@123`). The integration tests use the same data. Never use it on a
real installation.

## CSV student import

Admin → Students → Import CSV. Columns: `name,email,roll_no,department,year` (required) and
`section,advisor_email` (optional). A preview shows every row with its errors; only valid rows are imported
on confirmation. A random initial password is generated per student and shown once on the result page.

## Layout

```
src/domain        business rules, no web/DB deps (dates, overlap, 10-day limit, documents, transitions, access)
src/models.rs     row types, enums stored as TEXT
src/repositories  parameterized SQLx queries (+ transactional decide/create)
src/handlers      thin axum handlers per role (register, cr, student, approver, admin)
src/auth.rs       argon2, session user extractor, CSRF middleware, flash messages
src/templates.rs  Tera setup (templates/ are embedded in the binary; .html is auto-escaped)
src/seed.rs       optional demo data (seed --demo) and test fixtures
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

## Deploying (Render, HTTPS included)

GitHub Pages cannot run this server. `render.yaml` and the `Dockerfile` deploy it to Render, which serves it
over HTTPS automatically and stores the SQLite database and uploads under `/data`.

1. Push the repo to GitHub.
2. Render dashboard → **New → Blueprint** → pick this repo → **Apply**. The blueprint uses the **free plan**, which has no
   persistent disk: data is wiped on restart, redeploy and idle spin-down (demo use only). For real use set `plan: starter`
   and uncomment the `disk` block in `render.yaml`.
3. Open the `https://<name>.onrender.com` URL, go to `/setup` and create the admin **immediately**.
4. Optional: add `SMTP_*` variables in the service's Environment tab to send real emails.

`PRODUCTION=true` (set in the blueprint) marks the session cookie `Secure`. Back up the `/data` disk regularly.

## Security notes

- Responses carry hardening headers (CSP, `X-Frame-Options: DENY`, `nosniff`, referrer policy).
- First-run admin setup: set `SETUP_TOKEN` to require a secret setup code. In production
  (`PRODUCTION=true`, automatic on Vercel) setup stays disabled until `SETUP_TOKEN` is set, so nobody
  can claim an empty instance.
