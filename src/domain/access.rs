//! Role and ownership checks as pure functions.
use super::{Role, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub user_id: i64,
    pub role: Role,
}

/// Who is connected to a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestScope {
    pub student_user_id: i64,
    pub advisor_user_id: Option<i64>,
    /// HOD of the student's department.
    pub hod_user_id: Option<i64>,
}

pub fn can_view(actor: Actor, scope: RequestScope) -> bool {
    match actor.role {
        Role::Admin => true,
        Role::Student => scope.student_user_id == actor.user_id,
        Role::Advisor => scope.advisor_user_id == Some(actor.user_id),
        Role::Hod => scope.hod_user_id == Some(actor.user_id),
    }
}

/// Whether `actor` is the approver the request is currently routed to.
pub fn can_decide(actor: Actor, scope: RequestScope, status: Status) -> bool {
    match (actor.role, status) {
        (Role::Advisor, Status::PendingAdvisor) => scope.advisor_user_id == Some(actor.user_id),
        (Role::Hod, Status::PendingHod) => scope.hod_user_id == Some(actor.user_id),
        _ => false,
    }
}

pub fn can_cancel(actor: Actor, scope: RequestScope, status: Status) -> bool {
    actor.role == Role::Student
        && scope.student_user_id == actor.user_id
        && status == Status::PendingAdvisor
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCOPE: RequestScope = RequestScope {
        student_user_id: 1,
        advisor_user_id: Some(2),
        hod_user_id: Some(3),
    };
    fn a(id: i64, role: Role) -> Actor {
        Actor { user_id: id, role }
    }

    #[test]
    fn viewing() {
        assert!(can_view(a(1, Role::Student), SCOPE));
        assert!(!can_view(a(9, Role::Student), SCOPE));
        assert!(can_view(a(2, Role::Advisor), SCOPE));
        assert!(!can_view(a(8, Role::Advisor), SCOPE));
        assert!(can_view(a(3, Role::Hod), SCOPE));
        assert!(!can_view(a(2, Role::Hod), SCOPE));
        assert!(can_view(a(99, Role::Admin), SCOPE));
    }

    #[test]
    fn deciding_only_when_routed() {
        assert!(can_decide(
            a(2, Role::Advisor),
            SCOPE,
            Status::PendingAdvisor
        ));
        assert!(!can_decide(a(2, Role::Advisor), SCOPE, Status::PendingHod));
        assert!(!can_decide(
            a(8, Role::Advisor),
            SCOPE,
            Status::PendingAdvisor
        ));
        assert!(can_decide(a(3, Role::Hod), SCOPE, Status::PendingHod));
        assert!(!can_decide(a(3, Role::Hod), SCOPE, Status::PendingAdvisor));
        assert!(!can_decide(
            a(99, Role::Admin),
            SCOPE,
            Status::PendingAdvisor
        ));
        assert!(!can_decide(
            a(1, Role::Student),
            SCOPE,
            Status::PendingAdvisor
        ));
    }

    #[test]
    fn cancelling() {
        assert!(can_cancel(
            a(1, Role::Student),
            SCOPE,
            Status::PendingAdvisor
        ));
        assert!(!can_cancel(a(1, Role::Student), SCOPE, Status::PendingHod));
        assert!(!can_cancel(
            a(9, Role::Student),
            SCOPE,
            Status::PendingAdvisor
        ));
        assert!(!can_cancel(
            a(2, Role::Advisor),
            SCOPE,
            Status::PendingAdvisor
        ));
    }
}
