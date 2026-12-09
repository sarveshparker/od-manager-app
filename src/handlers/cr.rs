//! Class representative: pre-check classmates' requests before the advisor decides.
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use serde::{Deserialize, Serialize};
use tower_sessions::Session;

use super::views::RequestRow;
use crate::auth::{CurrentUser, flash};
use crate::domain::access::{self, ClassKey};
use crate::domain::{Role, Verdict};
use crate::errors::{AppError, AppResult};
use crate::models::{RecommendationView, RequestView, Student};
use crate::repositories::{recommendations, requests, students};
use crate::state::AppState;
use crate::templates::{base_context, render};

pub fn class_of_student(s: &Student) -> ClassKey {
    ClassKey {
        department_id: s.department_id,
        year: s.year,
        section: s.section.clone(),
    }
}

pub fn class_of_request(v: &RequestView) -> ClassKey {
    ClassKey {
        department_id: v.department_id,
        year: v.year,
        section: v.section.clone(),
    }
}

async fn cr_student(state: &AppState, user: &CurrentUser) -> AppResult<Student> {
    user.require(&[Role::Student])?;
    if !user.0.is_cr {
        return Err(AppError::Forbidden);
    }
    students::find_by_user_id(&state.pool, user.0.id)
        .await?
        .ok_or(AppError::NotFound)
}

#[derive(Serialize)]
pub struct RecRow {
    cr_name: String,
    verdict: &'static str,
    positive: bool,
    comment: String,
    created_at: String,
}

impl From<&RecommendationView> for RecRow {
    fn from(r: &RecommendationView) -> Self {
        RecRow {
            cr_name: r.cr_name.clone(),
            verdict: r.verdict.label(),
            positive: r.verdict == Verdict::Recommend,
            comment: r.comment.clone(),
            created_at: r.created_at.clone(),
        }
    }
}

pub async fn recs_for(state: &AppState, request_id: i64) -> AppResult<Vec<RecRow>> {
    Ok(recommendations::for_request(&state.pool, request_id)
        .await?
        .iter()
        .map(RecRow::from)
        .collect())
}

#[derive(Serialize)]
struct QueueItem {
    #[serde(flatten)]
    row: RequestRow,
    recs: Vec<RecRow>,
}

pub async fn class_queue(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    let me = cr_student(&state, &user).await?;
    let pending = requests::pending_for_class(
        &state.pool,
        me.department_id,
        me.year,
        &me.section,
        user.0.id,
    )
    .await?;
    let mut items = Vec::new();
    for v in &pending {
        items.push(QueueItem {
            row: RequestRow::new(v, Some(user.actor())),
            recs: recs_for(&state, v.id).await?,
        });
    }
    let mut ctx = base_context(&session, Some(&user.0)).await?;
    ctx.insert("items", &items);
    Ok(render(&state, "cr_queue.html", &ctx)?.into_response())
}

#[derive(Deserialize)]
pub struct RecommendForm {
    verdict: String,
    #[serde(default)]
    comment: String,
}

pub async fn recommend(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
    Form(form): Form<RecommendForm>,
) -> AppResult<Response> {
    let me = cr_student(&state, &user).await?;
    let view = requests::find_view(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !access::cr_can_view(true, &class_of_student(&me), &class_of_request(&view)) {
        return Err(AppError::NotFound);
    }
    let verdict: Verdict = form
        .verdict
        .parse()
        .map_err(|_| AppError::BadRequest("verdict".into()))?;
    let comment = form.comment.trim();
    if comment.chars().count() > 500 {
        flash::push(
            &session,
            "danger",
            "Comment must be at most 500 characters.",
        )
        .await?;
    } else if verdict == Verdict::NotRecommend && comment.is_empty() {
        flash::push(
            &session,
            "danger",
            "Add a comment when you do not recommend a request.",
        )
        .await?;
    } else if !access::cr_can_recommend(
        true,
        user.0.id,
        &class_of_student(&me),
        view.student_user_id,
        &class_of_request(&view),
        view.status,
    ) {
        flash::push(
            &session,
            "danger",
            "This request can no longer be recommended.",
        )
        .await?;
    } else {
        recommendations::upsert(&state.pool, id, user.0.id, verdict, comment).await?;
        flash::push(
            &session,
            "success",
            "Your recommendation was saved for the advisor.",
        )
        .await?;
    }
    Ok(Redirect::to("/cr").into_response())
}
