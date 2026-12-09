use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Redirect, Response};

use crate::domain::DomainError;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found")]
    NotFound,
    #[error("forbidden")]
    Forbidden,
    #[error("authentication required")]
    Unauthenticated,
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("invalid or missing CSRF token")]
    Csrf,
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    #[error("session error: {0}")]
    Session(#[from] tower_sessions::session::Error),
    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    pub fn internal(e: impl std::fmt::Display) -> Self {
        AppError::Internal(e.to_string())
    }
}

fn page(status: StatusCode, title: &str, message: &str) -> Response {
    // Static escaping-free strings only: callers pass fixed messages.
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <link rel=\"stylesheet\" href=\"https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/css/bootstrap.min.css\"></head>\
         <body class=\"container py-5\"><h1>{title}</h1><p>{message}</p>\
         <a href=\"/\" class=\"btn btn-primary\">Back to home</a></body></html>"
    );
    (status, Html(body)).into_response()
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::NotFound => page(
                StatusCode::NOT_FOUND,
                "Not found",
                "That page or record does not exist.",
            ),
            AppError::Forbidden => page(
                StatusCode::FORBIDDEN,
                "Forbidden",
                "You do not have access to this page.",
            ),
            AppError::Unauthenticated => Redirect::to("/login").into_response(),
            AppError::Csrf => page(
                StatusCode::FORBIDDEN,
                "Invalid form token",
                "Your form expired or was invalid. Go back, reload the page and try again.",
            ),
            AppError::BadRequest(_) | AppError::Domain(_) => page(
                StatusCode::BAD_REQUEST,
                "Bad request",
                "The request could not be processed.",
            ),
            other => {
                tracing::error!("{other}");
                page(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong",
                    "An internal error occurred.",
                )
            }
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;
