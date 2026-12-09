use sqlx::SqlitePool;

use crate::domain::{AccountStatus, Role};
use crate::models::User;

macro_rules! cols {
    () => {
        "id, name, email, password_hash, role, department_id, is_active, created_at, approval_status, \
         (SELECT COALESCE(MAX(is_cr), 0) FROM students WHERE students.user_id = users.id) AS is_cr"
    };
}

pub async fn create(
    pool: &SqlitePool,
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
    pool: &SqlitePool,
    name: &str,
    email: &str,
    password_hash: &str,
    role: Role,
    department_id: Option<i64>,
    status: AccountStatus,
) -> Result<i64, sqlx::Error> {
    let r = sqlx::query(
        "INSERT INTO users (name, email, password_hash, role, department_id, approval_status) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(name)
    .bind(email.to_lowercase())
    .bind(password_hash)
    .bind(role)
    .bind(department_id)
    .bind(status)
    .execute(pool)
    .await?;
    Ok(r.last_insert_rowid())
}

pub async fn find_by_id(pool: &SqlitePool, id: i64) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(concat!("SELECT ", cols!(), " FROM users WHERE id = ?"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn find_by_email(pool: &SqlitePool, email: &str) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(concat!("SELECT ", cols!(), " FROM users WHERE email = ?"))
        .bind(email.trim().to_lowercase())
        .fetch_optional(pool)
        .await
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users ORDER BY role, name"
    ))
    .fetch_all(pool)
    .await
}

pub async fn list_by_role(pool: &SqlitePool, role: Role) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users WHERE role = ? AND is_active = 1 ORDER BY name"
    ))
    .bind(role)
    .fetch_all(pool)
    .await
}

pub async fn update(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    email: &str,
    role: Role,
    department_id: Option<i64>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE users SET name = ?, email = ?, role = ?, department_id = ? WHERE id = ?",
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

pub async fn set_active(pool: &SqlitePool, id: i64, active: bool) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE users SET is_active = ? WHERE id = ?")
        .bind(active)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}

pub async fn set_password(pool: &SqlitePool, id: i64, hash: &str) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(hash)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}

pub async fn count(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await
}

pub async fn list_pending(pool: &SqlitePool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users WHERE approval_status = 'pending' ORDER BY id"
    ))
    .fetch_all(pool)
    .await
}

pub async fn list_admins(pool: &SqlitePool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM users WHERE role = 'admin' AND is_active = 1 AND approval_status = 'approved'"
    ))
    .fetch_all(pool)
    .await
}

pub async fn set_approval_status(
    pool: &SqlitePool,
    id: i64,
    status: AccountStatus,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE users SET approval_status = ? WHERE id = ?")
        .bind(status)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}
