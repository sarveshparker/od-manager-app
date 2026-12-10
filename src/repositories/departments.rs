use sqlx::PgPool;

use crate::models::Department;

pub async fn create(
    pool: &PgPool,
    name: &str,
    hod_user_id: Option<i64>,
) -> Result<i64, sqlx::Error> {
    let r = sqlx::query_scalar::<_, i64>("INSERT INTO departments (name, hod_user_id) VALUES ($1, $2) RETURNING id")
        .bind(name)
        .bind(hod_user_id)
        .fetch_one(pool)
        .await?;
    Ok(r)
}

pub async fn list(pool: &PgPool) -> Result<Vec<Department>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, hod_user_id FROM departments ORDER BY name")
        .fetch_all(pool)
        .await
}

pub async fn find(pool: &PgPool, id: i64) -> Result<Option<Department>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, hod_user_id FROM departments WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update(
    pool: &PgPool,
    id: i64,
    name: &str,
    hod_user_id: Option<i64>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE departments SET name = $1, hod_user_id = $2 WHERE id = $3")
        .bind(name)
        .bind(hod_user_id)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}

pub async fn set_hod(
    pool: &PgPool,
    id: i64,
    hod_user_id: Option<i64>,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE departments SET hod_user_id = $1 WHERE id = $2")
        .bind(hod_user_id)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}
