use axum::response::Html;
use serde::Serialize;
use tera::{Context, Tera};
use tower_sessions::Session;

use crate::auth::{csrf, flash};
use crate::errors::{AppError, AppResult};
use crate::models::User;
use crate::state::AppState;

const TEMPLATES: &[(&str, &str)] = &[
    ("base.html", include_str!("../templates/base.html")),
    (
        "_request_table.html",
        include_str!("../templates/_request_table.html"),
    ),
    ("register.html", include_str!("../templates/register.html")),
    ("setup.html", include_str!("../templates/setup.html")),
    ("cr_queue.html", include_str!("../templates/cr_queue.html")),
    ("login.html", include_str!("../templates/login.html")),
    (
        "student_dashboard.html",
        include_str!("../templates/student_dashboard.html"),
    ),
    ("apply.html", include_str!("../templates/apply.html")),
    (
        "my_requests.html",
        include_str!("../templates/my_requests.html"),
    ),
    (
        "request_detail.html",
        include_str!("../templates/request_detail.html"),
    ),
    (
        "approvals_queue.html",
        include_str!("../templates/approvals_queue.html"),
    ),
    (
        "approvals_history.html",
        include_str!("../templates/approvals_history.html"),
    ),
    (
        "admin_users.html",
        include_str!("../templates/admin_users.html"),
    ),
    (
        "admin_user_form.html",
        include_str!("../templates/admin_user_form.html"),
    ),
    (
        "admin_departments.html",
        include_str!("../templates/admin_departments.html"),
    ),
    (
        "admin_students.html",
        include_str!("../templates/admin_students.html"),
    ),
    (
        "admin_student_form.html",
        include_str!("../templates/admin_student_form.html"),
    ),
    (
        "admin_import.html",
        include_str!("../templates/admin_import.html"),
    ),
    (
        "admin_import_preview.html",
        include_str!("../templates/admin_import_preview.html"),
    ),
    (
        "admin_import_result.html",
        include_str!("../templates/admin_import_result.html"),
    ),
    (
        "admin_requests.html",
        include_str!("../templates/admin_requests.html"),
    ),
    (
        "admin_reports.html",
        include_str!("../templates/admin_reports.html"),
    ),
];

/// Templates are embedded in the binary. Tera auto-escapes every `.html` template.
pub fn build() -> Result<Tera, tera::Error> {
    let mut tera = Tera::default();
    tera.add_raw_templates(TEMPLATES.iter().copied())?;
    Ok(tera)
}

#[derive(Serialize)]
struct UserCtx<'a> {
    id: i64,
    name: &'a str,
    email: &'a str,
    role: &'static str,
    role_label: &'static str,
    is_cr: bool,
}

/// Context shared by every page: current user, flash messages and the CSRF token.
pub async fn base_context(session: &Session, user: Option<&User>) -> AppResult<Context> {
    let mut ctx = Context::new();
    let user_ctx = user.map(|u| UserCtx {
        id: u.id,
        name: &u.name,
        email: &u.email,
        role: u.role.as_str(),
        role_label: u.role.label(),
        is_cr: u.is_cr,
    });
    ctx.insert("user", &user_ctx);
    ctx.insert("csrf_token", &csrf::token(session).await?);
    ctx.insert("flashes", &flash::take(session).await?);
    ctx.insert("errors", &Vec::<String>::new());
    Ok(ctx)
}

pub fn render(state: &AppState, template: &str, ctx: &Context) -> AppResult<Html<String>> {
    state
        .tera
        .render(template, ctx)
        .map(Html)
        .map_err(|e| AppError::internal(format!("template {template}: {e:?}")))
}
