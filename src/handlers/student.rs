use std::collections::HashMap;

use axum::extract::{Multipart, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Serialize;
use tower_sessions::Session;
use validator::Validate;

use super::files::validate_upload;
use super::views::{self, od_type_choices};
use super::{parse_date, today, validation_messages};
use crate::auth::{CurrentUser, flash, random_hex};
use crate::domain::{DomainError, OdType, Role, Status, rules};
use crate::errors::{AppError, AppResult};
use crate::models::Student;
use crate::repositories::requests::{self, NewRequest};
use crate::repositories::students;
use crate::state::AppState;
use crate::templates::{base_context, render};

pub async fn current_student(state: &AppState, user: &CurrentUser) -> AppResult<Student> {
    user.require(&[Role::Student])?;
    students::find_by_user_id(&state.pool, user.0.id)
        .await?
        .ok_or(AppError::NotFound)
}

#[derive(Serialize)]
struct StatusCount {
    label: &'static str,
    badge: &'static str,
    count: i64,
}

pub async fn dashboard(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    let student = current_student(&state, &user).await?;
    let counts: HashMap<Status, i64> = requests::status_counts_for_student(&state.pool, student.id)
        .await?
        .into_iter()
        .collect();
    let cards: Vec<StatusCount> = Status::ALL
        .iter()
        .map(|s| StatusCount {
            label: s.label(),
            badge: views::badge(*s),
            count: counts.get(s).copied().unwrap_or(0),
        })
        .collect();
    let recent: Vec<_> = requests::list_for_student(&state.pool, student.id)
        .await?
        .into_iter()
        .take(5)
        .collect();
    let mut ctx = base_context(&session, Some(&user.0)).await?;
    ctx.insert("cards", &cards);
    ctx.insert("requests", &views::rows(&recent, Some(user.actor())));
    Ok(render(&state, "student_dashboard.html", &ctx)?.into_response())
}

pub async fn my_requests(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    let student = current_student(&state, &user).await?;
    let all = requests::list_for_student(&state.pool, student.id).await?;
    let mut ctx = base_context(&session, Some(&user.0)).await?;
    ctx.insert("requests", &views::rows(&all, Some(user.actor())));
    Ok(render(&state, "my_requests.html", &ctx)?.into_response())
}

#[derive(Default, Serialize, Validate)]
pub struct ApplyForm {
    pub od_type: String,
    #[validate(length(max = 200, message = "Event name must be at most 200 characters"))]
    pub event_name: String,
    #[validate(length(
        min = 5,
        max = 1000,
        message = "Reason must be between 5 and 1000 characters"
    ))]
    pub reason: String,
    pub from_date: String,
    pub to_date: String,
}

async fn render_apply(
    state: &AppState,
    session: &Session,
    user: &CurrentUser,
    form: &ApplyForm,
    errors: Vec<String>,
    status: StatusCode,
) -> AppResult<Response> {
    let mut ctx = base_context(session, Some(&user.0)).await?;
    ctx.insert("form", form);
    ctx.insert("errors", &errors);
    ctx.insert("od_types", &od_type_choices());
    ctx.insert("today", &today().to_string());
    Ok((status, render(state, "apply.html", &ctx)?).into_response())
}

pub async fn apply_form(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    current_student(&state, &user).await?;
    let form = ApplyForm {
        od_type: "event".into(),
        ..Default::default()
    };
    render_apply(&state, &session, &user, &form, vec![], StatusCode::OK).await
}

pub async fn apply_submit(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    mut multipart: Multipart,
) -> AppResult<Response> {
    let student = current_student(&state, &user).await?;
    let mut form = ApplyForm::default();
    let mut upload: Option<(String, Vec<u8>)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
    {
        let name = field.name().unwrap_or_default().to_string();
        match name.as_str() {
            "document" => {
                let file_name = field.file_name().unwrap_or_default().to_string();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(e.to_string()))?;
                if !file_name.is_empty() || !bytes.is_empty() {
                    upload = Some((file_name, bytes.to_vec()));
                }
            }
            other => {
                let text = field
                    .text()
                    .await
                    .map_err(|e| AppError::BadRequest(e.to_string()))?;
                match other {
                    "od_type" => form.od_type = text,
                    "event_name" => form.event_name = text.trim().to_string(),
                    "reason" => form.reason = text.trim().to_string(),
                    "from_date" => form.from_date = text,
                    "to_date" => form.to_date = text,
                    _ => {}
                }
            }
        }
    }

    let mut errors = Vec::new();
    if let Err(e) = form.validate() {
        errors.extend(validation_messages(&e));
    }
    let od_type: Option<OdType> = form.od_type.parse().ok();
    if od_type.is_none() {
        errors.push("Choose a valid OD type".into());
    }
    let dates = match rules::validate_dates(
        parse_date(&form.from_date),
        parse_date(&form.to_date),
        today(),
    ) {
        Ok(d) => Some(d),
        Err(e) => {
            errors.push(e.to_string());
            None
        }
    };
    let mut ext = None;
    if let Some((name, bytes)) = &upload {
        match validate_upload(name, bytes) {
            Ok(e) => ext = Some(e),
            Err(msg) => errors.push(msg),
        }
    }
    if let (Some(t), None) = (od_type, &upload)
        && let Err(e) = rules::check_document(t, false)
    {
        errors.push(e.to_string());
    }
    let (Some(od_type), Some((from, to)), true) = (od_type, dates, errors.is_empty()) else {
        return render_apply(
            &state,
            &session,
            &user,
            &form,
            errors,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    };

    let stored = match (&upload, ext) {
        (Some((_, bytes)), Some(ext)) => {
            let name = format!("{}.{ext}", random_hex(16));
            tokio::fs::create_dir_all(&state.config.upload_dir)
                .await
                .map_err(AppError::internal)?;
            tokio::fs::write(state.config.upload_dir.join(&name), bytes)
                .await
                .map_err(AppError::internal)?;
            Some(name)
        }
        _ => None,
    };
    let event_name = (!form.event_name.is_empty()).then_some(form.event_name.as_str());
    let result = requests::create(
        &state.pool,
        &NewRequest {
            student_id: student.id,
            od_type,
            event_name,
            reason: &form.reason,
            from_date: from,
            to_date: to,
            document_path: stored.as_deref(),
        },
    )
    .await;
    match result {
        Ok(id) => {
            flash::push(
                &session,
                "success",
                "Your OD request was submitted to your class advisor.",
            )
            .await?;
            if let Some(view) = requests::find_view(&state.pool, id).await?
                && let Some(to) =
                    requests::approver_email(&state.pool, &view, Role::Advisor).await?
            {
                state
                    .mailer
                    .send(
                        &to,
                        "New OD request awaiting your approval",
                        &format!(
                            "{} ({}) requested OD from {} to {}.",
                            view.student_name, view.roll_no, view.from_date, view.to_date
                        ),
                    )
                    .await;
            }
            Ok(Redirect::to(&format!("/requests/{id}")).into_response())
        }
        Err(AppError::Domain(e @ (DomainError::Overlap | DomainError::DocumentRequired(_)))) => {
            if let Some(name) = stored {
                let _ = tokio::fs::remove_file(state.config.upload_dir.join(name)).await;
            }
            render_apply(
                &state,
                &session,
                &user,
                &form,
                vec![e.to_string()],
                StatusCode::UNPROCESSABLE_ENTITY,
            )
            .await
        }
        Err(e) => {
            if let Some(name) = stored {
                let _ = tokio::fs::remove_file(state.config.upload_dir.join(name)).await;
            }
            Err(e)
        }
    }
}
