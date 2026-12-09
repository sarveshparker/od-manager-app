use sqlx::SqlitePool;

pub struct Report {
    pub by_department: Vec<(String, i64)>,
    pub by_month: Vec<(String, i64)>,
    pub by_type: Vec<(String, i64)>,
    pub by_status: Vec<(String, i64)>,
}

pub async fn build(pool: &SqlitePool) -> Result<Report, sqlx::Error> {
    let by_department = sqlx::query_as(
        "SELECT d.name, COUNT(r.id) FROM departments d \
         LEFT JOIN students s ON s.department_id = d.id \
         LEFT JOIN od_requests r ON r.student_id = s.id \
         GROUP BY d.id ORDER BY d.name",
    )
    .fetch_all(pool)
    .await?;
    let by_month = sqlx::query_as(
        "SELECT substr(from_date, 1, 7), COUNT(*) FROM od_requests GROUP BY 1 ORDER BY 1",
    )
    .fetch_all(pool)
    .await?;
    let by_type = sqlx::query_as(
        "SELECT od_type, COUNT(*) FROM od_requests GROUP BY od_type ORDER BY od_type",
    )
    .fetch_all(pool)
    .await?;
    let by_status =
        sqlx::query_as("SELECT status, COUNT(*) FROM od_requests GROUP BY status ORDER BY status")
            .fetch_all(pool)
            .await?;
    Ok(Report {
        by_department,
        by_month,
        by_type,
        by_status,
    })
}
