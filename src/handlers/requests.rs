//! Routes shared by several roles: request detail, document download and student cancel.
use axum::extract::{Path, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Redirect, Response};
use tower_sessions::Session;

use super::cr;
use super::files::{content_type, is_safe_stored_name};
use super::views::{ApprovalRow, RequestRow};
use crate::auth::{CurrentUser, flash};
use crate::domain::access;
use crate::domain::{ApprovalAction, Role};
use crate::errors::{AppError, AppResult};
use crate::models::RequestView;
use crate::repositories::{approvals, requests, students};
use crate::state::AppState;
use crate::templates::{base_context, render};

/// Loads a request only if the user may see it; otherwise 404 (never reveals existence).
pub async fn load_visible(state: &AppState, user: &CurrentUser, id: i64) -> AppResult<RequestView> {
    let view = requests::find_view(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if access::can_view(user.actor(), requests::scope_of(&view)) {
        return Ok(view);
    }
    // A class representative may also see their classmates' requests.
    if user.0.role == Role::Student
        && user.0.is_cr
        && let Some(me) = students::find_by_user_id(&state.pool, user.0.id).await?
        && access::cr_can_view(
            true,
            &cr::class_of_student(&me),
            &cr::class_of_request(&view),
        )
    {
        return Ok(view);
    }
    Err(AppError::NotFound)
}

pub async fn detail(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let view = load_visible(&state, &user, id).await?;
    let history: Vec<ApprovalRow> = approvals::list_for_request(&state.pool, id)
        .await?
        .iter()
        .map(ApprovalRow::from)
        .collect();
    let mut ctx = base_context(&session, Some(&user.0)).await?;
    ctx.insert("r", &RequestRow::new(&view, Some(user.actor())));
    ctx.insert("history", &history);
    ctx.insert("recs", &cr::recs_for(&state, id).await?);
    let can_recommend = if user.0.is_cr && user.0.role == Role::Student {
        match students::find_by_user_id(&state.pool, user.0.id).await? {
            Some(me) => access::cr_can_recommend(
                true,
                user.0.id,
                &cr::class_of_student(&me),
                view.student_user_id,
                &cr::class_of_request(&view),
                view.status,
            ),
            None => false,
        }
    } else {
        false
    };
    ctx.insert("can_recommend", &can_recommend);
    Ok(render(&state, "request_detail.html", &ctx)?.into_response())
}

pub async fn document(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let view = load_visible(&state, &user, id).await?;
    let name = view.document_path.ok_or(AppError::NotFound)?;
    if !is_safe_stored_name(&name) {
        return Err(AppError::NotFound);
    }
    let bytes = tokio::fs::read(state.config.upload_dir.join(&name))
        .await
        .map_err(|_| AppError::NotFound)?;
    let mut resp = bytes.into_response();
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type(&name)),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    let disposition = format!(
        "attachment; filename=\"od-proof-{id}.{}\"",
        name.rsplit('.').next().unwrap_or("bin")
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&disposition).map_err(AppError::internal)?,
    );
    Ok(resp)
}

pub async fn cancel(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    user.require(&[Role::Student])?;
    match requests::decide(
        &state.pool,
        id,
        user.actor(),
        ApprovalAction::Cancel,
        "Cancelled by student",
    )
    .await
    {
        Ok(_) => flash::push(&session, "success", "Request cancelled.").await?,
        Err(AppError::Domain(e)) => flash::push(&session, "danger", e.to_string()).await?,
        Err(e) => return Err(e),
    }
    Ok(Redirect::to(&format!("/requests/{id}")).into_response())
}
