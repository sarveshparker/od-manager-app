use chrono::NaiveDate;

use super::{ApprovalAction, DomainError, OdType, Role, Status};

pub const MAX_DAYS: i64 = 10;

/// Inclusive number of days covered by the range.
pub fn duration_days(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days() + 1
}

pub fn validate_dates(
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<(NaiveDate, NaiveDate), DomainError> {
    let (from, to) = match (from, to) {
        (Some(f), Some(t)) => (f, t),
        _ => return Err(DomainError::DatesRequired),
    };
    if to < from {
        return Err(DomainError::ToBeforeFrom);
    }
    if from < today {
        return Err(DomainError::FromInPast);
    }
    if duration_days(from, to) > MAX_DAYS {
        return Err(DomainError::TooLong(MAX_DAYS));
    }
    Ok((from, to))
}

pub fn ranges_overlap(a: (NaiveDate, NaiveDate), b: (NaiveDate, NaiveDate)) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}

/// `existing` must contain only ranges of active (not rejected/cancelled) requests.
pub fn check_no_overlap(
    new: (NaiveDate, NaiveDate),
    existing: &[(NaiveDate, NaiveDate)],
) -> Result<(), DomainError> {
    if existing.iter().any(|e| ranges_overlap(new, *e)) {
        Err(DomainError::Overlap)
    } else {
        Ok(())
    }
}

pub fn check_document(od_type: OdType, has_document: bool) -> Result<(), DomainError> {
    if od_type.requires_document() && !has_document {
        Err(DomainError::DocumentRequired(od_type.label().to_string()))
    } else {
        Ok(())
    }
}

/// Result of a valid transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    pub status: Status,
    pub approver_role: Option<Role>,
}

fn to(status: Status) -> Transition {
    Transition {
        status,
        approver_role: status.approver_role(),
    }
}

/// Initial state of a newly submitted request.
pub fn initial_status() -> Transition {
    to(Status::PendingAdvisor)
}

/// Computes the next state. `actor_role` is the role of whoever performs `action`.
pub fn next_status(
    current: Status,
    actor_role: Role,
    action: ApprovalAction,
    comment: &str,
) -> Result<Transition, DomainError> {
    let invalid = || {
        DomainError::InvalidTransition(format!(
            "{} cannot {} a request that is {}",
            actor_role.label(),
            action.as_str(),
            current.label()
        ))
    };
    match action {
        ApprovalAction::Cancel => {
            if actor_role == Role::Student && current == Status::PendingAdvisor {
                Ok(to(Status::Cancelled))
            } else {
                Err(invalid())
            }
        }
        ApprovalAction::Approve | ApprovalAction::Reject => {
            if current.approver_role() != Some(actor_role) {
                return Err(invalid());
            }
            if action == ApprovalAction::Reject {
                if comment.trim().is_empty() {
                    return Err(DomainError::CommentRequired);
                }
                return Ok(to(Status::Rejected));
            }
            match current {
                Status::PendingAdvisor => Ok(to(Status::PendingHod)),
                Status::PendingHod => Ok(to(Status::Approved)),
                _ => Err(invalid()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    const TODAY: (i32, u32, u32) = (2026, 6, 10);
    fn today() -> NaiveDate {
        d(TODAY.0, TODAY.1, TODAY.2)
    }

    #[test]
    fn dates_required() {
        assert_eq!(
            validate_dates(None, Some(today()), today()),
            Err(DomainError::DatesRequired)
        );
        assert_eq!(
            validate_dates(Some(today()), None, today()),
            Err(DomainError::DatesRequired)
        );
    }

    #[test]
    fn to_must_not_precede_from() {
        assert_eq!(
            validate_dates(Some(d(2026, 6, 12)), Some(d(2026, 6, 11)), today()),
            Err(DomainError::ToBeforeFrom)
        );
        assert!(validate_dates(Some(d(2026, 6, 12)), Some(d(2026, 6, 12)), today()).is_ok());
    }

    #[test]
    fn from_cannot_be_in_past_but_today_ok() {
        assert_eq!(
            validate_dates(Some(d(2026, 6, 9)), Some(d(2026, 6, 10)), today()),
            Err(DomainError::FromInPast)
        );
        assert!(validate_dates(Some(today()), Some(today()), today()).is_ok());
    }

    #[test]
    fn ten_day_limit() {
        assert!(validate_dates(Some(d(2026, 6, 10)), Some(d(2026, 6, 19)), today()).is_ok());
        assert_eq!(
            validate_dates(Some(d(2026, 6, 10)), Some(d(2026, 6, 20)), today()),
            Err(DomainError::TooLong(10))
        );
    }

    #[test]
    fn overlap_detection() {
        let existing = [(d(2026, 6, 15), d(2026, 6, 18))];
        assert!(check_no_overlap((d(2026, 6, 18), d(2026, 6, 20)), &existing).is_err());
        assert!(check_no_overlap((d(2026, 6, 13), d(2026, 6, 15)), &existing).is_err());
        assert!(check_no_overlap((d(2026, 6, 16), d(2026, 6, 17)), &existing).is_err());
        assert!(check_no_overlap((d(2026, 6, 19), d(2026, 6, 20)), &existing).is_ok());
        assert!(check_no_overlap((d(2026, 6, 10), d(2026, 6, 14)), &existing).is_ok());
        assert!(check_no_overlap((d(2026, 6, 10), d(2026, 6, 14)), &[]).is_ok());
    }

    #[test]
    fn document_requirement() {
        for t in [OdType::Competition, OdType::Placement, OdType::Workshop] {
            assert!(check_document(t, false).is_err());
            assert!(check_document(t, true).is_ok());
        }
        for t in [OdType::Event, OdType::Sports, OdType::Other] {
            assert!(check_document(t, false).is_ok());
        }
    }

    #[test]
    fn valid_transitions() {
        let t = next_status(
            Status::PendingAdvisor,
            Role::Advisor,
            ApprovalAction::Approve,
            "",
        )
        .unwrap();
        assert_eq!(t.status, Status::PendingHod);
        assert_eq!(t.approver_role, Some(Role::Hod));
        let t = next_status(Status::PendingHod, Role::Hod, ApprovalAction::Approve, "").unwrap();
        assert_eq!(t.status, Status::Approved);
        assert_eq!(t.approver_role, None);
        let t = next_status(
            Status::PendingAdvisor,
            Role::Advisor,
            ApprovalAction::Reject,
            "no",
        )
        .unwrap();
        assert_eq!(t.status, Status::Rejected);
        let t = next_status(Status::PendingHod, Role::Hod, ApprovalAction::Reject, "no").unwrap();
        assert_eq!(t.status, Status::Rejected);
        let t = next_status(
            Status::PendingAdvisor,
            Role::Student,
            ApprovalAction::Cancel,
            "",
        )
        .unwrap();
        assert_eq!(t.status, Status::Cancelled);
    }

    #[test]
    fn reject_needs_comment() {
        assert_eq!(
            next_status(
                Status::PendingAdvisor,
                Role::Advisor,
                ApprovalAction::Reject,
                "  "
            ),
            Err(DomainError::CommentRequired)
        );
    }

    #[test]
    fn invalid_transitions() {
        use ApprovalAction::*;
        use Status::*;
        // HOD cannot act before the advisor.
        assert!(next_status(PendingAdvisor, Role::Hod, Approve, "").is_err());
        // Advisor cannot act on HOD stage.
        assert!(next_status(PendingHod, Role::Advisor, Approve, "").is_err());
        // Student cannot cancel once with HOD or finished.
        assert!(next_status(PendingHod, Role::Student, Cancel, "").is_err());
        for s in [Approved, Rejected, Cancelled] {
            for r in [Role::Student, Role::Advisor, Role::Hod, Role::Admin] {
                for a in [Approve, Reject, Cancel] {
                    assert!(next_status(s, r, a, "c").is_err(), "{s:?} {r:?} {a:?}");
                }
            }
        }
        // Admin and students cannot approve.
        assert!(next_status(PendingAdvisor, Role::Admin, Approve, "").is_err());
        assert!(next_status(PendingAdvisor, Role::Student, Approve, "").is_err());
        // Others cannot cancel.
        assert!(next_status(PendingAdvisor, Role::Advisor, Cancel, "").is_err());
    }
}
