use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use serde::{Deserialize, Serialize};
use tower_sessions::Session;

use super::cr;
use super::views::{self, badge};
use crate::auth::{CurrentUser, flash};
use crate::domain::{ApprovalAction, Role};
use crate::errors::{AppError, AppResult};
use crate::repositories::requests;
use crate::state::AppState;
use crate::templates::{base_context, render};

const APPROVERS: &[Role] = &[Role::Advisor, Role::Hod];

pub async fn queue(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    user.require(APPROVERS)?;
    let pending = if user.0.role == Role::Advisor {
        requests::pending_for_advisor(&state.pool, user.0.id).await?
    } else {
        requests::pending_for_hod(&state.pool, user.0.id).await?
    };
    let mut items = Vec::new();
    for v in &pending {
        items.push(QueueItem {
            row: views::RequestRow::new(v, Some(user.actor())),
            recs: cr::recs_for(&state, v.id).await?,
        });
    }
    let mut ctx = base_context(&session, Some(&user.0)).await?;
    ctx.insert("items", &items);
    Ok(render(&state, "approvals_queue.html", &ctx)?.into_response())
}

#[derive(Serialize)]
struct QueueItem {
    #[serde(flatten)]
    row: views::RequestRow,
    recs: Vec<cr::RecRow>,
}

#[derive(Serialize)]
struct HistoryRow {
    #[serde(flatten)]
    request: views::RequestRow,
    decision: &'static str,
    decision_badge: &'static str,
    comment: String,
    decided_at: String,
}

pub async fn history(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    user.require(APPROVERS)?;
    let rows: Vec<HistoryRow> = requests::history_for_approver(&state.pool, user.0.id)
        .await?
        .into_iter()
        .map(|d| HistoryRow {
            request: views::RequestRow::new(&d.request, Some(user.actor())),
            decision: d.decision.label(),
            decision_badge: match d.decision {
                ApprovalAction::Approve => badge(crate::domain::Status::Approved),
                ApprovalAction::Reject => badge(crate::domain::Status::Rejected),
                ApprovalAction::Cancel => badge(crate::domain::Status::Cancelled),
            },
            comment: d.decision_comment,
            decided_at: d.decided_at,
        })
        .collect();
    let mut ctx = base_context(&session, Some(&user.0)).await?;
    ctx.insert("rows", &rows);
    Ok(render(&state, "approvals_history.html", &ctx)?.into_response())
}

#[derive(Deserialize)]
pub struct DecideForm {
    action: String,
    #[serde(default)]
    comment: String,
}

pub async fn decide(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
    Form(form): Form<DecideForm>,
) -> AppResult<Response> {
    user.require(APPROVERS)?;
    let action = match form.action.as_str() {
        "approve" => ApprovalAction::Approve,
        "reject" => ApprovalAction::Reject,
        _ => return Err(AppError::BadRequest("unknown action".into())),
    };
    if form.comment.chars().count() > 1000 {
        flash::push(
            &session,
            "danger",
            "Comment must be at most 1000 characters.",
        )
        .await?;
        return Ok(Redirect::to("/approvals").into_response());
    }
    match requests::decide(&state.pool, id, user.actor(), action, &form.comment).await {
        Ok(view) => {
            flash::push(
                &session,
                "success",
                format!("Request #{id} {}.", action.label().to_lowercase()),
            )
            .await?;
            // Notify the next approver, or the student when the flow ended.
            if let Some(next) = view.status.approver_role() {
                if let Some(to) = requests::approver_email(&state.pool, &view, next).await? {
                    state
                        .mailer
                        .send(
                            &to,
                            "OD request awaiting your approval",
                            &format!(
                                "Request #{id} from {} needs your decision.",
                                view.student_name
                            ),
                        )
                        .await;
                }
            } else if let Some(to) = requests::student_email(&state.pool, &view).await? {
                state
                    .mailer
                    .send(
                        &to,
                        "Your OD request was updated",
                        &format!("Request #{id} is now: {}.", view.status.label()),
                    )
                    .await;
            }
        }
        Err(AppError::Domain(e)) => flash::push(&session, "danger", e.to_string()).await?,
        Err(e) => return Err(e),
    }
    Ok(Redirect::to("/approvals").into_response())
}
