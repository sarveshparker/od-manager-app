pub mod admin;
pub mod approver;
pub mod auth;
pub mod cr;
pub mod files;
pub mod register;
pub mod requests;
pub mod student;
pub mod views;

use axum::response::{Html, IntoResponse, Redirect, Response};
use chrono::NaiveDate;
use validator::ValidationErrors;

use crate::domain::Role;

pub fn home_for(role: Role) -> &'static str {
    match role {
        Role::Student => "/student",
        Role::Advisor | Role::Hod => "/approvals",
        Role::Admin => "/admin/requests",
    }
}

pub async fn index(user: Option<crate::auth::CurrentUser>) -> Response {
    match user {
        Some(u) => Redirect::to(home_for(u.0.role)).into_response(),
        None => Redirect::to("/login").into_response(),
    }
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

pub fn opt_i64(s: &str) -> Option<i64> {
    s.trim().parse().ok()
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Human-readable messages from `validator` derive errors.
pub fn validation_messages(e: &ValidationErrors) -> Vec<String> {
    let mut out = Vec::new();
    for (field, errs) in e.field_errors() {
        for err in errs.iter() {
            out.push(match &err.message {
                Some(m) => m.to_string(),
                None => format!("{field} is invalid"),
            });
        }
    }
    out.sort();
    out
}

pub type Page = (axum::http::StatusCode, Html<String>);

pub fn page(status: axum::http::StatusCode, html: Html<String>) -> Page {
    (status, html)
}

/// Light structural email check for CSV import (the form paths use the `validator` crate).
pub fn looks_like_email(s: &str) -> bool {
    #[derive(validator::Validate)]
    struct E<'a> {
        #[validate(email)]
        e: &'a str,
    }
    use validator::Validate;
    E { e: s }.validate().is_ok()
}
