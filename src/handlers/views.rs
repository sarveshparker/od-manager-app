use serde::Serialize;

use crate::domain::access::{self, Actor};
use crate::domain::rules;
use crate::domain::{OdType, Status};
use crate::models::{ApprovalView, RequestView};
use crate::repositories::requests::scope_of;

pub fn badge(status: Status) -> &'static str {
    match status {
        Status::PendingAdvisor | Status::PendingHod => "warning text-dark",
        Status::Approved => "success",
        Status::Rejected => "danger",
        Status::Cancelled => "secondary",
    }
}

#[derive(Serialize)]
pub struct RequestRow {
    pub id: i64,
    pub student_name: String,
    pub roll_no: String,
    pub department_name: String,
    pub year: i64,
    pub section: String,
    pub od_type: &'static str,
    pub type_key: &'static str,
    pub event_name: String,
    pub reason: String,
    pub from_date: String,
    pub to_date: String,
    pub days: i64,
    pub status: &'static str,
    pub status_label: &'static str,
    pub badge: &'static str,
    pub has_document: bool,
    pub created_at: String,
    pub can_cancel: bool,
    pub can_decide: bool,
}

impl RequestRow {
    pub fn new(v: &RequestView, actor: Option<Actor>) -> Self {
        let scope = scope_of(v);
        RequestRow {
            id: v.id,
            student_name: v.student_name.clone(),
            roll_no: v.roll_no.clone(),
            department_name: v.department_name.clone(),
            year: v.year,
            section: v.section.clone(),
            od_type: v.od_type.label(),
            type_key: v.od_type.as_str(),
            event_name: v.event_name.clone().unwrap_or_default(),
            reason: v.reason.clone(),
            from_date: v.from_date.to_string(),
            to_date: v.to_date.to_string(),
            days: rules::duration_days(v.from_date, v.to_date),
            status: v.status.as_str(),
            status_label: v.status.label(),
            badge: badge(v.status),
            has_document: v.document_path.is_some(),
            created_at: v.created_at.clone(),
            can_cancel: actor.is_some_and(|a| access::can_cancel(a, scope, v.status)),
            can_decide: actor.is_some_and(|a| access::can_decide(a, scope, v.status)),
        }
    }
}

pub fn rows(views: &[RequestView], actor: Option<Actor>) -> Vec<RequestRow> {
    views.iter().map(|v| RequestRow::new(v, actor)).collect()
}

#[derive(Serialize)]
pub struct ApprovalRow {
    pub approver_name: String,
    pub approver_role: &'static str,
    pub action: &'static str,
    pub comment: String,
    pub acted_at: String,
}

impl From<&ApprovalView> for ApprovalRow {
    fn from(a: &ApprovalView) -> Self {
        ApprovalRow {
            approver_name: a.approver_name.clone(),
            approver_role: a.approver_role.label(),
            action: a.action.label(),
            comment: a.comment.clone(),
            acted_at: a.acted_at.clone(),
        }
    }
}

#[derive(Serialize)]
pub struct Choice {
    pub value: &'static str,
    pub label: &'static str,
    pub requires_document: bool,
}

pub fn od_type_choices() -> Vec<Choice> {
    OdType::ALL
        .iter()
        .map(|t| Choice {
            value: t.as_str(),
            label: t.label(),
            requires_document: t.requires_document(),
        })
        .collect()
}

pub fn status_choices() -> Vec<Choice> {
    Status::ALL
        .iter()
        .map(|s| Choice {
            value: s.as_str(),
            label: s.label(),
            requires_document: false,
        })
        .collect()
}
