use sqlx::SqlitePool;

use crate::domain::Verdict;
use crate::models::RecommendationView;

/// One recommendation per CR per request; recommending again replaces the earlier one.
pub async fn upsert(
    pool: &SqlitePool,
    request_id: i64,
    cr_user_id: i64,
    verdict: Verdict,
    comment: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO recommendations (request_id, cr_user_id, verdict, comment) VALUES (?, ?, ?, ?) \
         ON CONFLICT(request_id, cr_user_id) DO UPDATE SET verdict = excluded.verdict, \
         comment = excluded.comment, created_at = datetime('now')",
    )
    .bind(request_id)
    .bind(cr_user_id)
    .bind(verdict)
    .bind(comment.trim())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn for_request(
    pool: &SqlitePool,
    request_id: i64,
) -> Result<Vec<RecommendationView>, sqlx::Error> {
    sqlx::query_as(
        "SELECT u.name AS cr_name, r.verdict, r.comment, r.created_at \
         FROM recommendations r JOIN users u ON u.id = r.cr_user_id \
         WHERE r.request_id = ? ORDER BY r.id",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
}
