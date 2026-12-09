use std::sync::OnceLock;

use axum::Form;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;
use tower_sessions::Session;

use super::home_for;
use crate::auth::{self, CurrentUser, password};
use crate::domain::AccountStatus;
use crate::errors::AppResult;
use crate::repositories::users;
use crate::state::AppState;
use crate::templates::{base_context, render};

pub async fn login_form(
    State(state): State<AppState>,
    session: Session,
    user: Option<CurrentUser>,
) -> AppResult<Response> {
    if let Some(u) = user {
        return Ok(Redirect::to(home_for(u.0.role)).into_response());
    }
    if users::count(&state.pool).await? == 0 {
        return Ok(Redirect::to("/setup").into_response());
    }
    let mut ctx = base_context(&session, None).await?;
    ctx.insert("email", "");
    Ok(render(&state, "login.html", &ctx)?.into_response())
}

#[derive(Deserialize)]
pub struct LoginForm {
    email: String,
    password: String,
}

/// Hash used to keep response time similar when the email does not exist.
fn dummy_hash() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| password::hash("not-a-real-password").unwrap_or_default())
}

pub async fn login_submit(
    State(state): State<AppState>,
    session: Session,
    Form(form): Form<LoginForm>,
) -> AppResult<Response> {
    let user = users::find_by_email(&state.pool, &form.email).await?;
    let ok = match &user {
        Some(u) => password::verify(&form.password, &u.password_hash) && u.is_active,
        None => {
            password::verify(&form.password, dummy_hash());
            false
        }
    };
    // Only reveal the account state once the password was correct.
    let blocked = match &user {
        Some(u) if ok => match u.approval_status {
            AccountStatus::Pending => Some("Your account is waiting for admin approval."),
            AccountStatus::Rejected => {
                Some("Your registration was not approved. Contact the admin.")
            }
            AccountStatus::Approved => None,
        },
        _ => None,
    };
    if let Some(msg) = blocked {
        let mut ctx = base_context(&session, None).await?;
        ctx.insert("email", form.email.trim());
        ctx.insert("errors", &[msg]);
        return Ok((StatusCode::FORBIDDEN, render(&state, "login.html", &ctx)?).into_response());
    }
    match user {
        Some(u) if ok => {
            auth::login_session(&session, u.id).await?;
            tracing::info!(user_id = u.id, "login");
            Ok(Redirect::to(home_for(u.role)).into_response())
        }
        _ => {
            tracing::warn!("failed login attempt");
            let mut ctx = base_context(&session, None).await?;
            ctx.insert("email", form.email.trim());
            ctx.insert("errors", &["Invalid email or password."]);
            Ok((
                StatusCode::UNAUTHORIZED,
                render(&state, "login.html", &ctx)?,
            )
                .into_response())
        }
    }
}

pub async fn logout(session: Session) -> AppResult<Redirect> {
    session.flush().await?;
    Ok(Redirect::to("/login"))
}
