//! Pure business rules. No web or database dependencies live here.
pub mod access;
pub mod rules;
pub mod types;

pub use types::{AccountStatus, ApprovalAction, OdType, Role, Status, Verdict};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DomainError {
    #[error("From date and to date are required")]
    DatesRequired,
    #[error("To date must be on or after the from date")]
    ToBeforeFrom,
    #[error("From date cannot be in the past")]
    FromInPast,
    #[error("A request can cover at most {0} days")]
    TooLong(i64),
    #[error("These dates overlap with another active request")]
    Overlap,
    #[error("A proof document is required for {0} requests")]
    DocumentRequired(String),
    #[error("A comment is required when rejecting a request")]
    CommentRequired,
    #[error("Invalid status transition: {0}")]
    InvalidTransition(String),
    #[error("You are not allowed to perform this action")]
    NotAllowed,
}
