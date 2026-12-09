use sqlx::SqlitePool;

use crate::models::ApprovalView;

pub async fn list_for_request(
    pool: &SqlitePool,
    request_id: i64,
) -> Result<Vec<ApprovalView>, sqlx::Error> {
    sqlx::query_as(
        "SELECT a.id, a.request_id, a.approver_user_id, u.name AS approver_name, u.role AS approver_role, \
                a.action, a.comment, a.acted_at \
         FROM approvals a JOIN users u ON u.id = a.approver_user_id \
         WHERE a.request_id = ? ORDER BY a.id",
    )
    .bind(request_id)
    .fetch_all(pool)
    .await
}
