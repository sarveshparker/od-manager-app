use sqlx::{FromRow, SqlitePool};

use crate::domain::{AccountStatus, Role};
use crate::models::Student;

macro_rules! cols {
    () => {
        "id, user_id, roll_no, department_id, year, section, advisor_user_id, is_cr"
    };
}

#[derive(Default)]
pub struct NewStudent<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub password_hash: &'a str,
    pub roll_no: &'a str,
    pub department_id: i64,
    pub year: i64,
    pub section: &'a str,
    pub advisor_user_id: Option<i64>,
    pub is_cr: bool,
    pub status: AccountStatus,
}

/// Creates the user row and the student row atomically. Returns (user_id, student_id).
pub async fn create_with_user(
    pool: &SqlitePool,
    s: &NewStudent<'_>,
) -> Result<(i64, i64), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let user_id = sqlx::query(
        "INSERT INTO users (name, email, password_hash, role, department_id, approval_status) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(s.name)
    .bind(s.email.to_lowercase())
    .bind(s.password_hash)
    .bind(Role::Student)
    .bind(s.department_id)
    .bind(s.status)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    let student_id = sqlx::query(
        "INSERT INTO students (user_id, roll_no, department_id, year, section, advisor_user_id, is_cr) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(s.roll_no)
    .bind(s.department_id)
    .bind(s.year)
    .bind(s.section)
    .bind(s.advisor_user_id)
    .bind(s.is_cr)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    tx.commit().await?;
    Ok((user_id, student_id))
}

pub async fn find_by_user_id(
    pool: &SqlitePool,
    user_id: i64,
) -> Result<Option<Student>, sqlx::Error> {
    sqlx::query_as(concat!(
        "SELECT ",
        cols!(),
        " FROM students WHERE user_id = ?"
    ))
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

pub async fn roll_exists(pool: &SqlitePool, roll_no: &str) -> Result<bool, sqlx::Error> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM students WHERE roll_no = ?")
        .bind(roll_no)
        .fetch_one(pool)
        .await?;
    Ok(n > 0)
}

#[derive(Debug, FromRow)]
pub struct StudentRow {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub email: String,
    pub is_active: bool,
    pub roll_no: String,
    pub department_id: i64,
    pub department_name: String,
    pub year: i64,
    pub section: String,
    pub advisor_user_id: Option<i64>,
    pub advisor_name: Option<String>,
    pub is_cr: bool,
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<StudentRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT s.id, s.user_id, u.name, u.email, u.is_active, s.roll_no, s.department_id, \
                d.name AS department_name, s.year, s.section, s.advisor_user_id, a.name AS advisor_name, s.is_cr \
         FROM students s \
         JOIN users u ON u.id = s.user_id \
         JOIN departments d ON d.id = s.department_id \
         LEFT JOIN users a ON a.id = s.advisor_user_id \
         ORDER BY d.name, s.roll_no",
    )
    .fetch_all(pool)
    .await
}

pub async fn update(
    pool: &SqlitePool,
    id: i64,
    department_id: i64,
    year: i64,
    section: &str,
    advisor_user_id: Option<i64>,
) -> Result<u64, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let r = sqlx::query(
        "UPDATE students SET department_id = ?, year = ?, section = ?, advisor_user_id = ? WHERE id = ?",
    )
    .bind(department_id)
    .bind(year)
    .bind(section)
    .bind(advisor_user_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE users SET department_id = ? WHERE id = (SELECT user_id FROM students WHERE id = ?)",
    )
    .bind(department_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(r.rows_affected())
}

pub async fn set_cr(pool: &SqlitePool, id: i64, is_cr: bool) -> Result<u64, sqlx::Error> {
    let r = sqlx::query("UPDATE students SET is_cr = ? WHERE id = ?")
        .bind(is_cr)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}
