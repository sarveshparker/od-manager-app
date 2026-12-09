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

/// The class a student belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassKey {
    pub department_id: i64,
    pub year: i64,
    pub section: String,
}

/// A class representative may see requests of other students in their own class.
pub fn cr_can_view(is_cr: bool, cr_class: &ClassKey, request_class: &ClassKey) -> bool {
    is_cr && cr_class == request_class
}

/// A CR may recommend (or not) a classmate's request while it still waits for the advisor.
pub fn cr_can_recommend(
    is_cr: bool,
    cr_user_id: i64,
    cr_class: &ClassKey,
    student_user_id: i64,
    request_class: &ClassKey,
    status: Status,
) -> bool {
    cr_can_view(is_cr, cr_class, request_class)
        && cr_user_id != student_user_id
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

    fn class(d: i64, y: i64, s: &str) -> ClassKey {
        ClassKey {
            department_id: d,
            year: y,
            section: s.into(),
        }
    }

    #[test]
    fn class_rep_rules() {
        let mine = class(1, 3, "A");
        assert!(cr_can_view(true, &mine, &class(1, 3, "A")));
        assert!(!cr_can_view(false, &mine, &class(1, 3, "A")));
        assert!(!cr_can_view(true, &mine, &class(1, 3, "B")));
        assert!(!cr_can_view(true, &mine, &class(2, 3, "A")));
        assert!(!cr_can_view(true, &mine, &class(1, 2, "A")));
        assert!(cr_can_recommend(
            true,
            1,
            &mine,
            2,
            &class(1, 3, "A"),
            Status::PendingAdvisor
        ));
        // not for their own request, other stages, other classes, or non-CRs
        assert!(!cr_can_recommend(
            true,
            1,
            &mine,
            1,
            &class(1, 3, "A"),
            Status::PendingAdvisor
        ));
        assert!(!cr_can_recommend(
            true,
            1,
            &mine,
            2,
            &class(1, 3, "A"),
            Status::PendingHod
        ));
        assert!(!cr_can_recommend(
            true,
            1,
            &mine,
            2,
            &class(1, 3, "B"),
            Status::PendingAdvisor
        ));
        assert!(!cr_can_recommend(
            false,
            1,
            &mine,
            2,
            &class(1, 3, "A"),
            Status::PendingAdvisor
        ));
    }
}
