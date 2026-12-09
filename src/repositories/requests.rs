use chrono::NaiveDate;
use sqlx::{FromRow, QueryBuilder, Sqlite, SqlitePool};

use crate::domain::access::{self, Actor, RequestScope};
use crate::domain::{ApprovalAction, DomainError, OdType, Role, Status, rules};
use crate::errors::{AppError, AppResult};
use crate::models::RequestView;

macro_rules! view_cols {
    () => {
        "r.id, r.student_id, r.od_type, r.event_name, r.reason, r.from_date, r.to_date, \
         r.document_path, r.status, r.current_approver_role, r.created_at, r.updated_at, \
         s.user_id AS student_user_id, su.name AS student_name, s.roll_no, \
         s.department_id, d.name AS department_name, s.year, s.section, \
         s.advisor_user_id, d.hod_user_id"
    };
}
macro_rules! view_from {
    () => {
        " FROM od_requests r \
          JOIN students s ON s.id = r.student_id \
          JOIN users su ON su.id = s.user_id \
          JOIN departments d ON d.id = s.department_id"
    };
}

pub fn scope_of(v: &RequestView) -> RequestScope {
    RequestScope {
        student_user_id: v.student_user_id,
        advisor_user_id: v.advisor_user_id,
        hod_user_id: v.hod_user_id,
    }
}

pub async fn find_view(pool: &SqlitePool, id: i64) -> Result<Option<RequestView>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        view_cols!(),
        view_from!(),
        " WHERE r.id = ?"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn list_for_student(
    pool: &SqlitePool,
    student_id: i64,
) -> Result<Vec<RequestView>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        view_cols!(),
        view_from!(),
        " WHERE r.student_id = ? ORDER BY r.id DESC"
    ))
    .bind(student_id)
    .fetch_all(pool)
    .await
}

pub async fn status_counts_for_student(
    pool: &SqlitePool,
    student_id: i64,
) -> Result<Vec<(Status, i64)>, sqlx::Error> {
    sqlx::query_as("SELECT status, COUNT(*) FROM od_requests WHERE student_id = ? GROUP BY status")
        .bind(student_id)
        .fetch_all(pool)
        .await
}

pub async fn pending_for_advisor(
    pool: &SqlitePool,
    advisor_user_id: i64,
) -> Result<Vec<RequestView>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        view_cols!(),
        view_from!(),
        " WHERE r.status = 'pending_advisor' AND s.advisor_user_id = ? ORDER BY r.from_date, r.id"
    ))
    .bind(advisor_user_id)
    .fetch_all(pool)
    .await
}

pub async fn pending_for_hod(
    pool: &SqlitePool,
    hod_user_id: i64,
) -> Result<Vec<RequestView>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        view_cols!(),
        view_from!(),
        " WHERE r.status = 'pending_hod' AND d.hod_user_id = ? ORDER BY r.from_date, r.id"
    ))
    .bind(hod_user_id)
    .fetch_all(pool)
    .await
}

pub async fn pending_for_class(
    pool: &SqlitePool,
    department_id: i64,
    year: i64,
    section: &str,
    exclude_user_id: i64,
) -> Result<Vec<RequestView>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        view_cols!(),
        view_from!(),
        " WHERE r.status = 'pending_advisor' AND s.department_id = ? AND s.year = ? \
          AND s.section = ? AND s.user_id != ? ORDER BY r.from_date, r.id"
    ))
    .bind(department_id)
    .bind(year)
    .bind(section)
    .bind(exclude_user_id)
    .fetch_all(pool)
    .await
}

#[derive(Debug, FromRow)]
pub struct DecisionRow {
    #[sqlx(flatten)]
    pub request: RequestView,
    pub decision: ApprovalAction,
    pub decision_comment: String,
    pub decided_at: String,
}

pub async fn history_for_approver(
    pool: &SqlitePool,
    user_id: i64,
) -> Result<Vec<DecisionRow>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        view_cols!(),
        ", a.action AS decision, a.comment AS decision_comment, a.acted_at AS decided_at",
        view_from!(),
        " JOIN approvals a ON a.request_id = r.id \
          WHERE a.approver_user_id = ? ORDER BY a.id DESC"
    ))
    .bind(user_id)
    .fetch_all(pool)
    .await
}

#[derive(Debug, Default, Clone)]
pub struct Filters {
    pub status: Option<Status>,
    pub department_id: Option<i64>,
    pub od_type: Option<OdType>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

pub async fn list_filtered(
    pool: &SqlitePool,
    f: &Filters,
) -> Result<Vec<RequestView>, sqlx::Error> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(concat!(
        "SELECT ",
        view_cols!(),
        view_from!(),
        " WHERE 1 = 1"
    ));
    if let Some(s) = f.status {
        qb.push(" AND r.status = ").push_bind(s);
    }
    if let Some(d) = f.department_id {
        qb.push(" AND s.department_id = ").push_bind(d);
    }
    if let Some(t) = f.od_type {
        qb.push(" AND r.od_type = ").push_bind(t);
    }
    if let Some(from) = f.from {
        qb.push(" AND r.to_date >= ").push_bind(from);
    }
    if let Some(to) = f.to {
        qb.push(" AND r.from_date <= ").push_bind(to);
    }
    qb.push(" ORDER BY r.id DESC LIMIT 500");
    qb.build_query_as::<RequestView>().fetch_all(pool).await
}

pub async fn active_ranges(
    pool: &SqlitePool,
    student_id: i64,
) -> Result<Vec<(NaiveDate, NaiveDate)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT from_date, to_date FROM od_requests \
         WHERE student_id = ? AND status NOT IN ('rejected', 'cancelled')",
    )
    .bind(student_id)
    .fetch_all(pool)
    .await
}

pub struct NewRequest<'a> {
    pub student_id: i64,
    pub od_type: OdType,
    pub event_name: Option<&'a str>,
    pub reason: &'a str,
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub document_path: Option<&'a str>,
}

/// Re-checks document and overlap rules inside a transaction, then inserts.
pub async fn create(pool: &SqlitePool, n: &NewRequest<'_>) -> AppResult<i64> {
    rules::check_document(n.od_type, n.document_path.is_some())?;
    let mut tx = pool.begin().await?;
    let existing: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT from_date, to_date FROM od_requests \
         WHERE student_id = ? AND status NOT IN ('rejected', 'cancelled')",
    )
    .bind(n.student_id)
    .fetch_all(&mut *tx)
    .await?;
    rules::check_no_overlap((n.from_date, n.to_date), &existing)?;
    let init = rules::initial_status();
    let id = sqlx::query(
        "INSERT INTO od_requests (student_id, od_type, event_name, reason, from_date, to_date, \
         document_path, status, current_approver_role) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(n.student_id)
    .bind(n.od_type)
    .bind(n.event_name)
    .bind(n.reason)
    .bind(n.from_date)
    .bind(n.to_date)
    .bind(n.document_path)
    .bind(init.status)
    .bind(init.approver_role)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    tx.commit().await?;
    Ok(id)
}

/// Applies approve / reject / cancel. All checks happen here, independent of the UI.
pub async fn decide(
    pool: &SqlitePool,
    request_id: i64,
    actor: Actor,
    action: ApprovalAction,
    comment: &str,
) -> AppResult<RequestView> {
    let mut tx = pool.begin().await?;
    let view: RequestView = sqlx::query_as(concat!(
        "SELECT ",
        view_cols!(),
        view_from!(),
        " WHERE r.id = ?"
    ))
    .bind(request_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let scope = scope_of(&view);
    if !access::can_view(actor, scope) {
        return Err(AppError::NotFound);
    }
    let allowed = match action {
        ApprovalAction::Cancel => access::can_cancel(actor, scope, view.status),
        _ => access::can_decide(actor, scope, view.status),
    };
    if !allowed {
        // Let the state machine produce the more precise error when the status is the cause.
        rules::next_status(view.status, actor.role, action, comment)?;
        return Err(DomainError::NotAllowed.into());
    }
    let next = rules::next_status(view.status, actor.role, action, comment)?;
    let updated = sqlx::query(
        "UPDATE od_requests SET status = ?, current_approver_role = ?, updated_at = datetime('now') \
         WHERE id = ? AND status = ?",
    )
    .bind(next.status)
    .bind(next.approver_role)
    .bind(request_id)
    .bind(view.status)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(AppError::BadRequest("request changed concurrently".into()));
    }
    sqlx::query(
        "INSERT INTO approvals (request_id, approver_user_id, action, comment) VALUES (?, ?, ?, ?)",
    )
    .bind(request_id)
    .bind(actor.user_id)
    .bind(action)
    .bind(comment.trim())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut out = view;
    out.status = next.status;
    out.current_approver_role = next.approver_role;
    Ok(out)
}

/// Email addresses of whoever should act next (advisor or HOD) for notifications.
pub async fn approver_email(
    pool: &SqlitePool,
    v: &RequestView,
    role: Role,
) -> Result<Option<String>, sqlx::Error> {
    let uid = match role {
        Role::Advisor => v.advisor_user_id,
        Role::Hod => v.hod_user_id,
        _ => None,
    };
    match uid {
        Some(id) => {
            sqlx::query_scalar("SELECT email FROM users WHERE id = ?")
                .bind(id)
                .fetch_optional(pool)
                .await
        }
        None => Ok(None),
    }
}

pub async fn student_email(
    pool: &SqlitePool,
    v: &RequestView,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT email FROM users WHERE id = ?")
        .bind(v.student_user_id)
        .fetch_optional(pool)
        .await
}
