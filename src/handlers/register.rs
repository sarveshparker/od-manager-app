//! First-run admin setup and self sign-up for HODs, professors (class advisors) and class
//! representatives. Sign-ups stay pending until an admin approves them.
use axum::Form;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use serde::{Deserialize, Serialize};
use tower_sessions::Session;
use validator::Validate;

use super::{opt_i64, validation_messages};
use crate::auth::{self, flash, password};
use crate::domain::{AccountStatus, Role};
use crate::errors::{AppError, AppResult};
use crate::repositories::students::{self, NewStudent};
use crate::repositories::{departments, users};
use crate::state::AppState;
use crate::templates::{base_context, render};

pub const MIN_PASSWORD: usize = 8;

fn is_unique_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.is_unique_violation())
}

// ------------------------------------------------------------------ setup

#[derive(Default, Serialize, Deserialize, Validate)]
#[serde(default)]
pub struct SetupForm {
    #[validate(length(
        min = 1,
        max = 100,
        message = "Name is required (at most 100 characters)"
    ))]
    name: String,
    #[validate(email(message = "Enter a valid email address"))]
    email: String,
    #[serde(skip_serializing)]
    password: String,
    #[serde(skip_serializing)]
    confirm_password: String,
    #[serde(skip_serializing)]
    setup_code: String,
}

/// Setup is allowed when no setup code is configured (local use) or, in production, only with the code.
fn setup_gate(state: &AppState, provided: Option<&str>) -> Result<(), &'static str> {
    match (&state.config.setup_token, provided) {
        (None, _) if state.config.production => {
            Err("Setup is disabled until the SETUP_TOKEN environment variable is set on the server.")
        }
        (None, _) => Ok(()),
        (Some(_), None) => Ok(()),
        (Some(expected), Some(given)) => {
            if constant_time_eq(expected.as_bytes(), given.trim().as_bytes()) {
                Ok(())
            } else {
                Err("Wrong setup code")
            }
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

pub async fn setup_form(State(state): State<AppState>, session: Session) -> AppResult<Response> {
    if users::count(&state.pool).await? > 0 {
        return Err(AppError::NotFound);
    }
    let mut ctx = base_context(&session, None).await?;
    ctx.insert("form", &SetupForm::default());
    ctx.insert("needs_code", &state.config.setup_token.is_some());
    if let Err(msg) = setup_gate(&state, None) {
        ctx.insert("errors", &vec![msg.to_string()]);
    }
    Ok(render(&state, "setup.html", &ctx)?.into_response())
}

pub async fn setup_submit(
    State(state): State<AppState>,
    session: Session,
    Form(form): Form<SetupForm>,
) -> AppResult<Response> {
    if users::count(&state.pool).await? > 0 {
        return Err(AppError::NotFound);
    }
    let mut errors = form
        .validate()
        .err()
        .map(|e| validation_messages(&e))
        .unwrap_or_default();
    check_passwords(&form.password, &form.confirm_password, &mut errors);
    let code = (state.config.setup_token.is_some()).then_some(form.setup_code.as_str());
    let gate = if state.config.setup_token.is_some() {
        setup_gate(&state, code)
    } else {
        setup_gate(&state, None)
    };
    if let Err(msg) = gate {
        errors.insert(0, msg.to_string());
    }
    if !errors.is_empty() {
        let mut ctx = base_context(&session, None).await?;
        ctx.insert("form", &form);
        ctx.insert("errors", &errors);
        ctx.insert("needs_code", &state.config.setup_token.is_some());
        return Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            render(&state, "setup.html", &ctx)?,
        )
            .into_response());
    }
    let hash = password::hash(&form.password).map_err(AppError::internal)?;
    let id = users::create(
        &state.pool,
        form.name.trim(),
        form.email.trim(),
        &hash,
        Role::Admin,
        None,
    )
    .await?;
    auth::login_session(&session, id).await?;
    flash::push(
        &session,
        "success",
        "Admin account created. Add your departments next.",
    )
    .await?;
    Ok(Redirect::to("/admin/departments").into_response())
}

fn check_passwords(password: &str, confirm: &str, errors: &mut Vec<String>) {
    if password.chars().count() < MIN_PASSWORD {
        errors.push(format!(
            "Password must be at least {MIN_PASSWORD} characters"
        ));
    }
    if password != confirm {
        errors.push("The two passwords do not match".into());
    }
}

// --------------------------------------------------------------- register

#[derive(Default, Serialize, Deserialize, Validate)]
#[serde(default)]
pub struct RegisterForm {
    #[validate(length(
        min = 1,
        max = 100,
        message = "Name is required (at most 100 characters)"
    ))]
    name: String,
    #[validate(email(message = "Enter a valid email address"))]
    email: String,
    #[serde(skip_serializing)]
    password: String,
    #[serde(skip_serializing)]
    confirm_password: String,
    /// advisor | hod | cr
    role: String,
    department_id: String,
    roll_no: String,
    year: String,
    #[validate(length(max = 5, message = "Section must be at most 5 characters"))]
    section: String,
    advisor_user_id: String,
}

#[derive(Serialize)]
struct Opt {
    value: String,
    label: String,
}

async fn register_page(
    state: &AppState,
    session: &Session,
    form: &RegisterForm,
    errors: Vec<String>,
    status: StatusCode,
) -> AppResult<Response> {
    let depts: Vec<Opt> = departments::list(&state.pool)
        .await?
        .into_iter()
        .map(|d| Opt {
            value: d.id.to_string(),
            label: d.name,
        })
        .collect();
    let advisors: Vec<Opt> = users::list_by_role(&state.pool, Role::Advisor)
        .await?
        .into_iter()
        .filter(|u| u.approval_status == AccountStatus::Approved)
        .map(|u| Opt {
            value: u.id.to_string(),
            label: u.name,
        })
        .collect();
    let mut ctx = base_context(session, None).await?;
    ctx.insert("form", form);
    ctx.insert("errors", &errors);
    ctx.insert("departments", &depts);
    ctx.insert("advisors", &advisors);
    Ok((status, render(state, "register.html", &ctx)?).into_response())
}

pub async fn register_form(State(state): State<AppState>, session: Session) -> AppResult<Response> {
    if users::count(&state.pool).await? == 0 {
        return Ok(Redirect::to("/setup").into_response());
    }
    let form = RegisterForm {
        role: "advisor".into(),
        year: "1".into(),
        ..Default::default()
    };
    register_page(&state, &session, &form, vec![], StatusCode::OK).await
}

pub async fn register_submit(
    State(state): State<AppState>,
    session: Session,
    Form(form): Form<RegisterForm>,
) -> AppResult<Response> {
    if users::count(&state.pool).await? == 0 {
        return Ok(Redirect::to("/setup").into_response());
    }
    let mut errors = form
        .validate()
        .err()
        .map(|e| validation_messages(&e))
        .unwrap_or_default();
    check_passwords(&form.password, &form.confirm_password, &mut errors);
    let is_cr = form.role == "cr";
    let role = match form.role.as_str() {
        "advisor" => Some(Role::Advisor),
        "hod" => Some(Role::Hod),
        "cr" => Some(Role::Student),
        _ => {
            errors.push("Choose a role".into());
            None
        }
    };
    let dept = opt_i64(&form.department_id);
    match dept {
        Some(d) if departments::find(&state.pool, d).await?.is_some() => {}
        _ => errors.push("Choose your department".into()),
    }
    let year = opt_i64(&form.year).filter(|y| (1..=6).contains(y));
    let roll_no = form.roll_no.trim();
    let mut advisor = None;
    if is_cr {
        if roll_no.is_empty() || roll_no.chars().count() > 30 {
            errors.push("Roll number is required (at most 30 characters)".into());
        } else if students::roll_exists(&state.pool, roll_no).await? {
            errors.push("This roll number is already registered".into());
        }
        if year.is_none() {
            errors.push("Year must be between 1 and 6".into());
        }
        if let Some(a) = opt_i64(&form.advisor_user_id) {
            if users::find_by_id(&state.pool, a)
                .await?
                .is_some_and(|u| u.role == Role::Advisor && u.is_active)
            {
                advisor = Some(a);
            } else {
                errors.push("Choose a valid class advisor".into());
            }
        }
    }
    if errors.is_empty()
        && users::find_by_email(&state.pool, &form.email)
            .await?
            .is_some()
    {
        errors.push("An account with this email already exists".into());
    }
    let (Some(role), Some(dept), true) = (role, dept, errors.is_empty()) else {
        return register_page(
            &state,
            &session,
            &form,
            errors,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    };

    let hash = password::hash(&form.password).map_err(AppError::internal)?;
    let created = if is_cr {
        students::create_with_user(
            &state.pool,
            &NewStudent {
                name: form.name.trim(),
                email: form.email.trim(),
                password_hash: &hash,
                roll_no,
                department_id: dept,
                year: year.unwrap_or(1),
                section: form.section.trim(),
                advisor_user_id: advisor,
                is_cr: true,
                status: AccountStatus::Pending,
            },
        )
        .await
        .map(|_| ())
    } else {
        users::create_with_status(
            &state.pool,
            form.name.trim(),
            form.email.trim(),
            &hash,
            role,
            Some(dept),
            AccountStatus::Pending,
        )
        .await
        .map(|_| ())
    };
    match created {
        Ok(()) => {}
        Err(e) if is_unique_violation(&e) => {
            let errors = vec!["That email or roll number is already registered".to_string()];
            return register_page(
                &state,
                &session,
                &form,
                errors,
                StatusCode::UNPROCESSABLE_ENTITY,
            )
            .await;
        }
        Err(e) => return Err(e.into()),
    }
    for admin in users::list_admins(&state.pool).await? {
        state
            .mailer
            .send(
                &admin.email,
                "New OD Manager account awaiting approval",
                &format!(
                    "{} ({}) registered as {}.",
                    form.name.trim(),
                    form.email.trim(),
                    role.label()
                ),
            )
            .await;
    }
    flash::push(
        &session,
        "success",
        "Registration received. An admin must approve your account before you can log in.",
    )
    .await?;
    Ok(Redirect::to("/login").into_response())
}
