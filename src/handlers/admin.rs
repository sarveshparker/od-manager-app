use std::collections::{HashMap, HashSet};

use axum::Form;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use serde::{Deserialize, Serialize};
use tera::Context;
use tower_sessions::Session;
use validator::Validate;

use super::views::{self, od_type_choices, status_choices};
use super::{opt_i64, parse_date, validation_messages};
use crate::auth::{CurrentUser, flash, password, random_hex};
use crate::domain::{AccountStatus, Role};
use crate::errors::{AppError, AppResult};
use crate::models::{Department, User};
use crate::repositories::requests::Filters;
use crate::repositories::students::{self, NewStudent};
use crate::repositories::{departments, reports, requests, users};
use crate::state::AppState;
use crate::templates::{base_context, render};

fn admin(user: &CurrentUser) -> AppResult<()> {
    user.require(&[Role::Admin])
}

const MIN_PASSWORD: usize = 8;

fn is_unique_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.is_unique_violation())
}

async fn page(
    state: &AppState,
    session: &Session,
    user: &CurrentUser,
    template: &str,
    status: StatusCode,
    fill: impl FnOnce(&mut Context),
) -> AppResult<Response> {
    let mut ctx = base_context(session, Some(&user.0)).await?;
    fill(&mut ctx);
    Ok((status, render(state, template, &ctx)?).into_response())
}

// ---------------------------------------------------------------- users

#[derive(Serialize)]
struct UserRow {
    id: i64,
    name: String,
    email: String,
    role: &'static str,
    role_label: &'static str,
    department_name: String,
    is_active: bool,
    created_at: String,
    is_self: bool,
    pending: bool,
    status_label: &'static str,
    is_cr: bool,
}

fn dept_names(depts: &[Department]) -> HashMap<i64, String> {
    depts.iter().map(|d| (d.id, d.name.clone())).collect()
}

pub async fn users_list(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let depts = dept_names(&departments::list(&state.pool).await?);
    let rows: Vec<UserRow> = users::list(&state.pool)
        .await?
        .into_iter()
        .map(|u| UserRow {
            id: u.id,
            department_name: u
                .department_id
                .and_then(|d| depts.get(&d).cloned())
                .unwrap_or_default(),
            is_self: u.id == user.0.id,
            name: u.name,
            email: u.email,
            role: u.role.as_str(),
            role_label: u.role.label(),
            is_active: u.is_active,
            created_at: u.created_at,
            pending: u.approval_status == AccountStatus::Pending,
            status_label: u.approval_status.label(),
            is_cr: u.is_cr,
        })
        .collect();
    let (pending, others): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| r.pending);
    page(
        &state,
        &session,
        &user,
        "admin_users.html",
        StatusCode::OK,
        |c| {
            c.insert("pending", &pending);
            c.insert("users", &others);
        },
    )
    .await
}

/// Approves or rejects a self-registered account. Approving an HOD fills an empty HOD seat.
pub async fn user_review(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path((id, decision)): Path<(i64, String)>,
) -> AppResult<Response> {
    admin(&user)?;
    let target = target_user(&state, id).await?;
    let status = match decision.as_str() {
        "approve" => AccountStatus::Approved,
        "reject" => AccountStatus::Rejected,
        _ => return Err(AppError::NotFound),
    };
    users::set_approval_status(&state.pool, id, status).await?;
    if status == AccountStatus::Approved
        && target.role == Role::Hod
        && let Some(dept) = target.department_id
    {
        let seat_empty = departments::find(&state.pool, dept)
            .await?
            .is_some_and(|d| d.hod_user_id.is_none());
        if seat_empty {
            departments::set_hod(&state.pool, dept, Some(id)).await?;
        }
    }
    let (subject, body, flash_msg) = if status == AccountStatus::Approved {
        (
            "Your OD Manager account was approved",
            "You can now log in with the email and password you registered with.",
            "Account approved.",
        )
    } else {
        (
            "Your OD Manager registration was not approved",
            "Please contact the administrator.",
            "Account rejected.",
        )
    };
    state.mailer.send(&target.email, subject, body).await;
    flash::push(&session, "success", flash_msg).await?;
    Ok(Redirect::to("/admin/users").into_response())
}

pub async fn student_toggle_cr(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    admin(&user)?;
    let row = students::list(&state.pool)
        .await?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or(AppError::NotFound)?;
    students::set_cr(&state.pool, id, !row.is_cr).await?;
    let msg = if row.is_cr {
        "Class representative role removed."
    } else {
        "Student is now a class representative."
    };
    flash::push(&session, "success", msg).await?;
    Ok(Redirect::to("/admin/students").into_response())
}

#[derive(Default, Serialize, Deserialize, Validate)]
#[serde(default)]
pub struct UserForm {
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
    role: String,
    department_id: String,
}

#[derive(Serialize)]
struct Opt {
    value: String,
    label: String,
}

fn staff_roles() -> Vec<Opt> {
    [Role::Advisor, Role::Hod, Role::Admin]
        .iter()
        .map(|r| Opt {
            value: r.as_str().into(),
            label: r.label().into(),
        })
        .collect()
}

fn dept_opts(depts: &[Department]) -> Vec<Opt> {
    depts
        .iter()
        .map(|d| Opt {
            value: d.id.to_string(),
            label: d.name.clone(),
        })
        .collect()
}

async fn user_form_page(
    state: &AppState,
    session: &Session,
    user: &CurrentUser,
    form: &UserForm,
    editing: Option<&User>,
    errors: Vec<String>,
    status: StatusCode,
) -> AppResult<Response> {
    let depts = departments::list(&state.pool).await?;
    page(state, session, user, "admin_user_form.html", status, |c| {
        c.insert("form", form);
        c.insert("errors", &errors);
        c.insert("roles", &staff_roles());
        c.insert("departments", &dept_opts(&depts));
        c.insert("editing", &editing.map(|u| (u.id, u.role == Role::Student)));
    })
    .await
}

pub async fn user_new(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let form = UserForm {
        role: "advisor".into(),
        ..Default::default()
    };
    user_form_page(&state, &session, &user, &form, None, vec![], StatusCode::OK).await
}

fn check_user_form(
    form: &UserForm,
    require_password: bool,
    role_fixed: bool,
) -> (Vec<String>, Option<Role>, Option<i64>) {
    let mut errors = form
        .validate()
        .err()
        .map(|e| validation_messages(&e))
        .unwrap_or_default();
    let role = if role_fixed {
        Some(Role::Student)
    } else {
        match form.role.parse::<Role>() {
            Ok(r) if r != Role::Student => Some(r),
            _ => {
                errors.push("Choose a valid role".into());
                None
            }
        }
    };
    if require_password && form.password.chars().count() < MIN_PASSWORD {
        errors.push(format!(
            "Password must be at least {MIN_PASSWORD} characters"
        ));
    }
    let dept = opt_i64(&form.department_id);
    if matches!(role, Some(Role::Advisor | Role::Hod)) && dept.is_none() {
        errors.push("Advisors and HODs need a department".into());
    }
    (errors, role, dept)
}

pub async fn user_create(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Form(form): Form<UserForm>,
) -> AppResult<Response> {
    admin(&user)?;
    let (mut errors, role, dept) = check_user_form(&form, true, false);
    if errors.is_empty()
        && users::find_by_email(&state.pool, &form.email)
            .await?
            .is_some()
    {
        errors.push("A user with this email already exists".into());
    }
    if let (true, Some(d)) = (errors.is_empty(), dept)
        && departments::find(&state.pool, d).await?.is_none()
    {
        errors.push("Unknown department".into());
    }
    let Some(role) = role.filter(|_| errors.is_empty()) else {
        return user_form_page(
            &state,
            &session,
            &user,
            &form,
            None,
            errors,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    };
    let hash = password::hash(&form.password).map_err(AppError::internal)?;
    users::create(
        &state.pool,
        form.name.trim(),
        form.email.trim(),
        &hash,
        role,
        dept,
    )
    .await?;
    flash::push(&session, "success", "User created.").await?;
    Ok(Redirect::to("/admin/users").into_response())
}

async fn target_user(state: &AppState, id: i64) -> AppResult<User> {
    users::find_by_id(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn user_edit(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    admin(&user)?;
    let target = target_user(&state, id).await?;
    let form = UserForm {
        name: target.name.clone(),
        email: target.email.clone(),
        role: target.role.as_str().into(),
        department_id: target
            .department_id
            .map(|d| d.to_string())
            .unwrap_or_default(),
        ..Default::default()
    };
    user_form_page(
        &state,
        &session,
        &user,
        &form,
        Some(&target),
        vec![],
        StatusCode::OK,
    )
    .await
}

pub async fn user_update(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
    Form(form): Form<UserForm>,
) -> AppResult<Response> {
    admin(&user)?;
    let target = target_user(&state, id).await?;
    let is_student = target.role == Role::Student;
    let (mut errors, role, dept) = check_user_form(&form, false, is_student);
    let dept = if is_student {
        target.department_id
    } else {
        dept
    };
    if errors.is_empty()
        && let Some(other) = users::find_by_email(&state.pool, &form.email).await?
        && other.id != id
    {
        errors.push("A user with this email already exists".into());
    }
    if errors.is_empty() && id == user.0.id && role != Some(Role::Admin) {
        errors.push("You cannot remove your own admin role".into());
    }
    let Some(role) = role.filter(|_| errors.is_empty()) else {
        return user_form_page(
            &state,
            &session,
            &user,
            &form,
            Some(&target),
            errors,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    };
    users::update(
        &state.pool,
        id,
        form.name.trim(),
        form.email.trim(),
        role,
        dept,
    )
    .await?;
    flash::push(&session, "success", "User updated.").await?;
    Ok(Redirect::to("/admin/users").into_response())
}

pub async fn user_toggle(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    admin(&user)?;
    let target = target_user(&state, id).await?;
    if target.id == user.0.id {
        flash::push(
            &session,
            "danger",
            "You cannot deactivate your own account.",
        )
        .await?;
    } else {
        users::set_active(&state.pool, id, !target.is_active).await?;
        let msg = if target.is_active {
            "User deactivated."
        } else {
            "User reactivated."
        };
        flash::push(&session, "success", msg).await?;
    }
    Ok(Redirect::to("/admin/users").into_response())
}

#[derive(Deserialize)]
pub struct ResetForm {
    new_password: String,
}

pub async fn user_reset_password(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
    Form(form): Form<ResetForm>,
) -> AppResult<Response> {
    admin(&user)?;
    let target = target_user(&state, id).await?;
    if form.new_password.chars().count() < MIN_PASSWORD {
        flash::push(
            &session,
            "danger",
            format!("Password must be at least {MIN_PASSWORD} characters."),
        )
        .await?;
    } else {
        let hash = password::hash(&form.new_password).map_err(AppError::internal)?;
        users::set_password(&state.pool, id, &hash).await?;
        state
            .mailer
            .send(
                &target.email,
                "Your OD Manager password was reset",
                "An administrator reset your password. Contact them to receive the new one.",
            )
            .await;
        flash::push(&session, "success", "Password reset.").await?;
    }
    Ok(Redirect::to(&format!("/admin/users/{id}/edit")).into_response())
}

// ---------------------------------------------------------- departments

#[derive(Serialize)]
struct DeptRow {
    id: i64,
    name: String,
    hod_user_id: String,
}

pub async fn departments_list(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let rows: Vec<DeptRow> = departments::list(&state.pool)
        .await?
        .into_iter()
        .map(|d| DeptRow {
            id: d.id,
            name: d.name,
            hod_user_id: d.hod_user_id.map(|h| h.to_string()).unwrap_or_default(),
        })
        .collect();
    let hods: Vec<Opt> = users::list_by_role(&state.pool, Role::Hod)
        .await?
        .into_iter()
        .map(|u| Opt {
            value: u.id.to_string(),
            label: u.name,
        })
        .collect();
    page(
        &state,
        &session,
        &user,
        "admin_departments.html",
        StatusCode::OK,
        |c| {
            c.insert("departments", &rows);
            c.insert("hods", &hods);
        },
    )
    .await
}

#[derive(Deserialize, Validate)]
pub struct DeptForm {
    #[validate(length(
        min = 1,
        max = 100,
        message = "Department name is required (at most 100 characters)"
    ))]
    name: String,
    #[serde(default)]
    hod_user_id: String,
}

async fn hod_ok(state: &AppState, hod: Option<i64>) -> AppResult<bool> {
    Ok(match hod {
        None => true,
        Some(id) => users::find_by_id(&state.pool, id)
            .await?
            .is_some_and(|u| u.role == Role::Hod && u.is_active),
    })
}

pub async fn department_create(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Form(form): Form<DeptForm>,
) -> AppResult<Response> {
    admin(&user)?;
    save_department(&state, &session, None, form).await
}

pub async fn department_update(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
    Form(form): Form<DeptForm>,
) -> AppResult<Response> {
    admin(&user)?;
    departments::find(&state.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    save_department(&state, &session, Some(id), form).await
}

async fn save_department(
    state: &AppState,
    session: &Session,
    id: Option<i64>,
    form: DeptForm,
) -> AppResult<Response> {
    let hod = opt_i64(&form.hod_user_id);
    let mut errors = form
        .validate()
        .err()
        .map(|e| validation_messages(&e))
        .unwrap_or_default();
    if !hod_ok(state, hod).await? {
        errors.push("Choose an active user with the HOD role".into());
    }
    if let Some(e) = errors.first() {
        flash::push(session, "danger", e.clone()).await?;
        return Ok(Redirect::to("/admin/departments").into_response());
    }
    let name = form.name.trim();
    let result = match id {
        Some(id) => departments::update(&state.pool, id, name, hod)
            .await
            .map(|_| ()),
        None => departments::create(&state.pool, name, hod)
            .await
            .map(|_| ()),
    };
    match result {
        Ok(()) => flash::push(session, "success", "Department saved.").await?,
        Err(e) if is_unique_violation(&e) => {
            flash::push(
                session,
                "danger",
                "A department with this name already exists.",
            )
            .await?
        }
        Err(e) => return Err(e.into()),
    }
    Ok(Redirect::to("/admin/departments").into_response())
}

// ------------------------------------------------------------- students

#[derive(Serialize)]
struct StudentRowView {
    id: i64,
    name: String,
    email: String,
    roll_no: String,
    department_name: String,
    year: i64,
    section: String,
    advisor_name: String,
    is_active: bool,
    is_cr: bool,
}

pub async fn students_list(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let rows: Vec<StudentRowView> = students::list(&state.pool)
        .await?
        .into_iter()
        .map(|s| StudentRowView {
            id: s.id,
            name: s.name,
            email: s.email,
            roll_no: s.roll_no,
            department_name: s.department_name,
            year: s.year,
            section: s.section,
            advisor_name: s.advisor_name.unwrap_or_default(),
            is_active: s.is_active,
            is_cr: s.is_cr,
        })
        .collect();
    page(
        &state,
        &session,
        &user,
        "admin_students.html",
        StatusCode::OK,
        |c| c.insert("students", &rows),
    )
    .await
}

#[derive(Default, Serialize, Deserialize, Validate)]
#[serde(default)]
pub struct StudentForm {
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
    #[validate(length(
        min = 1,
        max = 30,
        message = "Roll number is required (at most 30 characters)"
    ))]
    roll_no: String,
    department_id: String,
    year: String,
    #[validate(length(max = 5, message = "Section must be at most 5 characters"))]
    section: String,
    advisor_user_id: String,
}

async fn student_form_page(
    state: &AppState,
    session: &Session,
    user: &CurrentUser,
    form: &StudentForm,
    editing: Option<i64>,
    errors: Vec<String>,
    status: StatusCode,
) -> AppResult<Response> {
    let depts = departments::list(&state.pool).await?;
    let advisors: Vec<Opt> = users::list_by_role(&state.pool, Role::Advisor)
        .await?
        .into_iter()
        .map(|u| Opt {
            value: u.id.to_string(),
            label: u.name,
        })
        .collect();
    page(
        state,
        session,
        user,
        "admin_student_form.html",
        status,
        |c| {
            c.insert("form", form);
            c.insert("errors", &errors);
            c.insert("editing", &editing);
            c.insert("departments", &dept_opts(&depts));
            c.insert("advisors", &advisors);
        },
    )
    .await
}

pub async fn student_new(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let form = StudentForm {
        year: "1".into(),
        ..Default::default()
    };
    student_form_page(&state, &session, &user, &form, None, vec![], StatusCode::OK).await
}

struct StudentFields {
    department_id: i64,
    year: i64,
    advisor: Option<i64>,
}

async fn check_student_form(
    state: &AppState,
    form: &StudentForm,
    creating: bool,
) -> AppResult<(Vec<String>, Option<StudentFields>)> {
    let mut errors = form
        .validate()
        .err()
        .map(|e| validation_messages(&e))
        .unwrap_or_default();
    if creating && form.password.chars().count() < MIN_PASSWORD {
        errors.push(format!(
            "Password must be at least {MIN_PASSWORD} characters"
        ));
    }
    let dept = opt_i64(&form.department_id);
    if let Some(d) = dept {
        if departments::find(&state.pool, d).await?.is_none() {
            errors.push("Unknown department".into());
        }
    } else {
        errors.push("Choose a department".into());
    }
    let year = opt_i64(&form.year).filter(|y| (1..=6).contains(y));
    if year.is_none() {
        errors.push("Year must be between 1 and 6".into());
    }
    let advisor = opt_i64(&form.advisor_user_id);
    if let Some(a) = advisor
        && !users::find_by_id(&state.pool, a)
            .await?
            .is_some_and(|u| u.role == Role::Advisor && u.is_active)
    {
        errors.push("Choose an active class advisor".into());
    }
    match (dept, year, errors.is_empty()) {
        (Some(department_id), Some(year), true) => Ok((
            errors,
            Some(StudentFields {
                department_id,
                year,
                advisor,
            }),
        )),
        _ => Ok((errors, None)),
    }
}

pub async fn student_create(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Form(form): Form<StudentForm>,
) -> AppResult<Response> {
    admin(&user)?;
    let (mut errors, fields) = check_student_form(&state, &form, true).await?;
    if errors.is_empty() {
        if users::find_by_email(&state.pool, &form.email)
            .await?
            .is_some()
        {
            errors.push("A user with this email already exists".into());
        }
        if students::roll_exists(&state.pool, form.roll_no.trim()).await? {
            errors.push("This roll number already exists".into());
        }
    }
    let Some(f) = fields.filter(|_| errors.is_empty()) else {
        return student_form_page(
            &state,
            &session,
            &user,
            &form,
            None,
            errors,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    };
    let hash = password::hash(&form.password).map_err(AppError::internal)?;
    students::create_with_user(
        &state.pool,
        &NewStudent {
            name: form.name.trim(),
            email: form.email.trim(),
            password_hash: &hash,
            roll_no: form.roll_no.trim(),
            department_id: f.department_id,
            year: f.year,
            section: form.section.trim(),
            advisor_user_id: f.advisor,
            ..Default::default()
        },
    )
    .await?;
    flash::push(&session, "success", "Student created.").await?;
    Ok(Redirect::to("/admin/students").into_response())
}

pub async fn student_edit(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    admin(&user)?;
    let row = students::list(&state.pool)
        .await?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or(AppError::NotFound)?;
    let form = StudentForm {
        name: row.name,
        email: row.email,
        roll_no: row.roll_no,
        department_id: row.department_id.to_string(),
        year: row.year.to_string(),
        section: row.section,
        advisor_user_id: row
            .advisor_user_id
            .map(|a| a.to_string())
            .unwrap_or_default(),
        ..Default::default()
    };
    student_form_page(
        &state,
        &session,
        &user,
        &form,
        Some(id),
        vec![],
        StatusCode::OK,
    )
    .await
}

/// Only department, year, section and advisor are editable here; identity changes go through Users.
pub async fn student_update(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Path(id): Path<i64>,
    Form(form): Form<StudentForm>,
) -> AppResult<Response> {
    admin(&user)?;
    let existing = students::list(&state.pool)
        .await?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or(AppError::NotFound)?;
    let section_ok = form.section.chars().count() <= 5;
    let (mut errors, fields) = {
        let mut errs = Vec::new();
        let dept = opt_i64(&form.department_id);
        match dept {
            Some(d) if departments::find(&state.pool, d).await?.is_some() => {}
            _ => errs.push("Choose a valid department".to_string()),
        }
        let year = opt_i64(&form.year).filter(|y| (1..=6).contains(y));
        if year.is_none() {
            errs.push("Year must be between 1 and 6".into());
        }
        if !section_ok {
            errs.push("Section must be at most 5 characters".into());
        }
        let advisor = opt_i64(&form.advisor_user_id);
        if let Some(a) = advisor
            && !users::find_by_id(&state.pool, a)
                .await?
                .is_some_and(|u| u.role == Role::Advisor && u.is_active)
        {
            errs.push("Choose an active class advisor".into());
        }
        let f = match (dept, year) {
            (Some(department_id), Some(year)) if errs.is_empty() => Some(StudentFields {
                department_id,
                year,
                advisor,
            }),
            _ => None,
        };
        (errs, f)
    };
    let Some(f) = fields else {
        errors.dedup();
        let mut shown = form;
        shown.name = existing.name;
        shown.email = existing.email;
        shown.roll_no = existing.roll_no;
        return student_form_page(
            &state,
            &session,
            &user,
            &shown,
            Some(id),
            errors,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    };
    students::update(
        &state.pool,
        id,
        f.department_id,
        f.year,
        form.section.trim(),
        f.advisor,
    )
    .await?;
    flash::push(&session, "success", "Student updated.").await?;
    Ok(Redirect::to("/admin/students").into_response())
}

// ------------------------------------------------------------ CSV import

const IMPORT_KEY: &str = "import_rows";
const MAX_IMPORT_ROWS: usize = 1000;
const MAX_IMPORT_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Deserialize, Clone)]
struct ImportRow {
    line: usize,
    name: String,
    email: String,
    roll_no: String,
    department_id: i64,
    department: String,
    year: i64,
    section: String,
    advisor_user_id: Option<i64>,
    advisor_email: String,
    errors: Vec<String>,
}

pub async fn import_form(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    page(
        &state,
        &session,
        &user,
        "admin_import.html",
        StatusCode::OK,
        |_| {},
    )
    .await
}

pub async fn import_preview(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    mut multipart: Multipart,
) -> AppResult<Response> {
    admin(&user)?;
    let mut data: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
    {
        if field.name() == Some("file") {
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(e.to_string()))?;
            data = Some(bytes.to_vec());
        }
    }
    let Some(data) = data.filter(|d| !d.is_empty()) else {
        return page(
            &state,
            &session,
            &user,
            "admin_import.html",
            StatusCode::UNPROCESSABLE_ENTITY,
            |c| {
                c.insert("errors", &["Choose a CSV file to upload."]);
            },
        )
        .await;
    };
    if data.len() > MAX_IMPORT_BYTES {
        return page(
            &state,
            &session,
            &user,
            "admin_import.html",
            StatusCode::UNPROCESSABLE_ENTITY,
            |c| {
                c.insert("errors", &["The CSV file must be 1 MB or smaller."]);
            },
        )
        .await;
    }
    let (rows, file_errors) = parse_import(&state, &data).await?;
    let valid: Vec<&ImportRow> = rows.iter().filter(|r| r.errors.is_empty()).collect();
    session.insert(IMPORT_KEY, &valid).await?;
    let (valid_count, invalid_count) = (valid.len(), rows.len() - valid.len());
    page(
        &state,
        &session,
        &user,
        "admin_import_preview.html",
        StatusCode::OK,
        |c| {
            c.insert("rows", &rows);
            c.insert("errors", &file_errors);
            c.insert("valid_count", &valid_count);
            c.insert("invalid_count", &invalid_count);
        },
    )
    .await
}

async fn parse_import(state: &AppState, data: &[u8]) -> AppResult<(Vec<ImportRow>, Vec<String>)> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(data);
    let headers: Vec<String> = match reader.headers() {
        Ok(h) => h.iter().map(|s| s.trim().to_lowercase()).collect(),
        Err(e) => return Ok((vec![], vec![format!("Could not read the CSV header: {e}")])),
    };
    let required = ["name", "email", "roll_no", "department", "year"];
    let missing: Vec<String> = required
        .iter()
        .filter(|r| !headers.iter().any(|h| h == *r))
        .map(|r| format!("Missing column: {r}"))
        .collect();
    if !missing.is_empty() {
        return Ok((vec![], missing));
    }
    let col = |name: &str| headers.iter().position(|h| h == name);
    let depts: HashMap<String, i64> = departments::list(&state.pool)
        .await?
        .into_iter()
        .map(|d| (d.name.to_lowercase(), d.id))
        .collect();
    let advisors: HashMap<String, i64> = users::list_by_role(&state.pool, Role::Advisor)
        .await?
        .into_iter()
        .map(|u| (u.email.to_lowercase(), u.id))
        .collect();
    let mut seen_emails = HashSet::new();
    let mut seen_rolls = HashSet::new();
    let mut rows = Vec::new();
    let mut file_errors = Vec::new();
    for (i, rec) in reader.records().enumerate() {
        if rows.len() >= MAX_IMPORT_ROWS {
            file_errors.push(format!("Only the first {MAX_IMPORT_ROWS} rows were read."));
            break;
        }
        let line = i + 2;
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                file_errors.push(format!("Line {line}: unreadable row ({e})"));
                continue;
            }
        };
        let get = |name: &str| {
            col(name)
                .and_then(|c| rec.get(c))
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let mut errors = Vec::new();
        let name = get("name");
        let email = get("email").to_lowercase();
        let roll_no = get("roll_no");
        let department = get("department");
        let section = get("section");
        let advisor_email = get("advisor_email").to_lowercase();
        if name.is_empty() || name.chars().count() > 100 {
            errors.push("Name is required (max 100 characters)".to_string());
        }
        if !crate::handlers::looks_like_email(&email) {
            errors.push("Invalid email".into());
        } else if !seen_emails.insert(email.clone()) {
            errors.push("Duplicate email in file".into());
        } else if users::find_by_email(&state.pool, &email).await?.is_some() {
            errors.push("Email already registered".into());
        }
        if roll_no.is_empty() || roll_no.chars().count() > 30 {
            errors.push("Roll number is required (max 30 characters)".into());
        } else if !seen_rolls.insert(roll_no.clone()) {
            errors.push("Duplicate roll number in file".into());
        } else if students::roll_exists(&state.pool, &roll_no).await? {
            errors.push("Roll number already exists".into());
        }
        let department_id = depts.get(&department.to_lowercase()).copied();
        if department_id.is_none() {
            errors.push(format!("Unknown department '{department}'"));
        }
        let year = get("year")
            .parse::<i64>()
            .ok()
            .filter(|y| (1..=6).contains(y));
        if year.is_none() {
            errors.push("Year must be 1-6".into());
        }
        if section.chars().count() > 5 {
            errors.push("Section must be at most 5 characters".into());
        }
        let advisor_user_id = if advisor_email.is_empty() {
            None
        } else {
            let a = advisors.get(&advisor_email).copied();
            if a.is_none() {
                errors.push(format!("Unknown advisor '{advisor_email}'"));
            }
            a
        };
        rows.push(ImportRow {
            line,
            name,
            email,
            roll_no,
            department_id: department_id.unwrap_or(0),
            department,
            year: year.unwrap_or(0),
            section,
            advisor_user_id,
            advisor_email,
            errors,
        });
    }
    if rows.is_empty() && file_errors.is_empty() {
        file_errors.push("The file has no data rows.".into());
    }
    Ok((rows, file_errors))
}

#[derive(Serialize)]
struct ImportResult {
    name: String,
    email: String,
    roll_no: String,
    temp_password: String,
    error: String,
}

pub async fn import_confirm(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let rows: Vec<ImportRow> = session.remove(IMPORT_KEY).await?.unwrap_or_default();
    if rows.is_empty() {
        flash::push(
            &session,
            "warning",
            "Nothing to import. Upload a CSV file first.",
        )
        .await?;
        return Ok(Redirect::to("/admin/students/import").into_response());
    }
    let mut results = Vec::new();
    for r in rows {
        let temp = random_hex(8);
        let hash = password::hash(&temp).map_err(AppError::internal)?;
        let res = students::create_with_user(
            &state.pool,
            &NewStudent {
                name: &r.name,
                email: &r.email,
                password_hash: &hash,
                roll_no: &r.roll_no,
                department_id: r.department_id,
                year: r.year,
                section: &r.section,
                advisor_user_id: r.advisor_user_id,
                ..Default::default()
            },
        )
        .await;
        results.push(match res {
            Ok(_) => ImportResult {
                name: r.name,
                email: r.email,
                roll_no: r.roll_no,
                temp_password: temp,
                error: String::new(),
            },
            Err(e) => {
                tracing::warn!("import row {} failed: {e}", r.line);
                ImportResult {
                    name: r.name,
                    email: r.email,
                    roll_no: r.roll_no,
                    temp_password: String::new(),
                    error: "Could not be created (duplicate?)".into(),
                }
            }
        });
    }
    page(
        &state,
        &session,
        &user,
        "admin_import_result.html",
        StatusCode::OK,
        |c| c.insert("results", &results),
    )
    .await
}

// ------------------------------------------------------ requests, reports

#[derive(Deserialize, Default, Serialize)]
#[serde(default)]
pub struct FilterQuery {
    status: String,
    department_id: String,
    od_type: String,
    from: String,
    to: String,
}

pub async fn all_requests(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
    Query(q): Query<FilterQuery>,
) -> AppResult<Response> {
    admin(&user)?;
    let filters = Filters {
        status: q.status.parse().ok(),
        department_id: opt_i64(&q.department_id),
        od_type: q.od_type.parse().ok(),
        from: parse_date(&q.from),
        to: parse_date(&q.to),
    };
    let list = requests::list_filtered(&state.pool, &filters).await?;
    let depts = departments::list(&state.pool).await?;
    page(
        &state,
        &session,
        &user,
        "admin_requests.html",
        StatusCode::OK,
        |c| {
            c.insert("requests", &views::rows(&list, Some(user.actor())));
            c.insert("q", &q);
            c.insert("statuses", &status_choices());
            c.insert("od_types", &od_type_choices());
            c.insert("departments", &dept_opts(&depts));
        },
    )
    .await
}

pub async fn reports_page(
    State(state): State<AppState>,
    session: Session,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let r = reports::build(&state.pool).await?;
    page(
        &state,
        &session,
        &user,
        "admin_reports.html",
        StatusCode::OK,
        |c| {
            c.insert("by_department", &r.by_department);
            c.insert("by_month", &r.by_month);
            c.insert("by_type", &r.by_type);
            c.insert("by_status", &r.by_status);
        },
    )
    .await
}

/// Prevents spreadsheet formula injection from user-controlled labels.
fn csv_safe(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    }
}

pub async fn reports_export(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<Response> {
    admin(&user)?;
    let r = reports::build(&state.pool).await?;
    let mut w = csv::Writer::from_writer(vec![]);
    w.write_record(["dimension", "label", "count"])
        .map_err(AppError::internal)?;
    for (dim, list) in [
        ("department", &r.by_department),
        ("month", &r.by_month),
        ("type", &r.by_type),
        ("status", &r.by_status),
    ] {
        for (label, count) in list {
            w.write_record([dim, &csv_safe(label), &count.to_string()])
                .map_err(AppError::internal)?;
        }
    }
    let bytes = w.into_inner().map_err(AppError::internal)?;
    let mut resp = bytes.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"od-report.csv\""),
    );
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::csv_safe;

    #[test]
    fn neutralises_formulas() {
        assert_eq!(csv_safe("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(csv_safe("Computer Science"), "Computer Science");
    }
}
