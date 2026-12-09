use sqlx::SqlitePool;

use crate::models::Department;

pub async fn create(
    pool: &SqlitePool,
    name: &str,
    hod_user_id: Option<i64>,
) -> Result<i64, sqlx::Error> {
    let r = sqlx::query("INSERT INTO departments (name, hod_user_id) VALUES (?, ?)")
        .bind(name)
        .bind(hod_user_id)
        .execute(pool)
        .await?;
    Ok(r.last_insert_rowid())
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<Department>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, hod_user_id FROM departments ORDER BY name")
        .fetch_all(pool)
        .await
}

pub async fn find(pool: &SqlitePool, id: i64) -> Result<Option<Department>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, hod_user_id FROM departments WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update(
    pool: &SqlitePool,
    id: i64,
    name: &str,
    hod_user_id: Option<i64>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE departments SET name = ?, hod_user_id = ? WHERE id = ?")
        .bind(name)
        .bind(hod_user_id)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}

pub async fn set_hod(
    pool: &SqlitePool,
    id: i64,
    hod_user_id: Option<i64>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE departments SET hod_user_id = ? WHERE id = ?")
        .bind(hod_user_id)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}
