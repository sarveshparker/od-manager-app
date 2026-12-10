use sqlx::PgPool;

use crate::domain::{AccountStatus, Role};
use crate::models::User;

macro_rules! cols {
    () => {
        "id, name, email, password_hash, role, department_id, is_active, created_at, approval_status, \
         COALESCE((SELECT bool_or(is_cr) FROM students WHERE students.user_id = users.id), FALSE) AS is_cr"
    };
}

pub async fn create(
    pool: &PgPool,
    name: &str,
    email: &str,
    password_hash: &str,
    role: Role,
    department_id: Option<i64>,
) -> Result<i64, sqlx::Error> {
    create_with_status(
        pool,
        name,
        email,
        password_hash,
        role,
        department_id,
        AccountStatus::Approved,
    )
    .await
}

pub async fn create_with_status(
    pool: &PgPool,
    name: &str,
    email: &str,
    password_hash: &str,
    role: Role,
    department_id: Option<i64>,
    status: AccountStatus,
) -> Result<i64, sqlx::Error> {
    let r = sqlx::query_scalar::<_, i64>(
        "INSERT INTO users (name, email, password_hash, role, department_id, approval_status) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(name)
    .bind(email.to_lowercase())
    .bind(password_hash)
    .bind(role)
    .bind(department_id)
    .bind(status)
    .fetch_one(pool)
    .await?;
    Ok(r)
}

pub async fn find_by_id(pool: &PgPool, id: i64) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(concat!("SELECT ", cols!(), " FROM users WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn find_by_email(pool: &PgPool, email: &str) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(concat!("SELECT ", cols!(), " FROM users WHERE email = $1"))
        .bind(email.trim().to_lowercase())
        .fetch_optional(pool)
        .await
}

pub async fn list(pool: &PgPool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users ORDER BY role, name"
    ))
    .fetch_all(pool)
    .await
}

pub async fn list_by_role(pool: &PgPool, role: Role) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users WHERE role = $1 AND is_active ORDER BY name"
    ))
    .bind(role)
    .fetch_all(pool)
    .await
}

pub async fn update(
    pool: &PgPool,
    id: i64,
    name: &str,
    email: &str,
    role: Role,
    department_id: Option<i64>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE users SET name = $1, email = $2, role = $3, department_id = $4 WHERE id = $5",
    )
    .bind(name)
    .bind(email.to_lowercase())
    .bind(role)
    .bind(department_id)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

pub async fn set_active(pool: &PgPool, id: i64, active: bool) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE users SET is_active = $1 WHERE id = $2")
        .bind(active)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}

pub async fn set_password(pool: &PgPool, id: i64, hash: &str) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(hash)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}

pub async fn count(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await
}

pub async fn list_pending(pool: &PgPool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users WHERE approval_status = 'pending' ORDER BY id"
    ))
    .fetch_all(pool)
    .await
}

pub async fn list_admins(pool: &PgPool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users WHERE role = 'admin' AND is_active AND approval_status = 'approved'"
    ))
    .fetch_all(pool)
    .await
}

pub async fn set_approval_status(
    pool: &PgPool,
    id: i64,
    status: AccountStatus,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE users SET approval_status = $1 WHERE id = $2")
        .bind(status)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}
