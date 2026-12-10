mod common;
use axum::http::StatusCode;
use common::*;

#[tokio::test]
async fn login_and_access_control_basics() {
    let app = TestApp::new().await;
    let mut anon = app.client();
    let r = anon.get("/student").await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location.as_deref(), Some("/login"));
    assert_eq!(anon.get("/login").await.status, StatusCode::OK);

    let mut bad = app.client();
    let r = bad.login("student1@college.test", "wrong-password").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(r.body.contains("Invalid email or password"));
    let r = bad.login("nobody@college.test", "whatever").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    let mut s = app.student(1).await;
    assert_eq!(s.home, "/student");
    assert_eq!(s.get("/student").await.status, StatusCode::OK);
    // role checks: a student cannot open admin or approver pages
    assert_eq!(s.get("/admin/users").await.status, StatusCode::FORBIDDEN);
    assert_eq!(s.get("/approvals").await.status, StatusCode::FORBIDDEN);
    // logout
    let r = s.post_form("/student", "/logout", &[]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(s.get("/student").await.location.as_deref(), Some("/login"));
}

#[tokio::test]
async fn csrf_is_required_on_posts() {
    let app = TestApp::new().await;
    let mut s = app.student(1).await;
    let r = s.post_form_raw("/logout", &[]).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = s
        .post_form_raw("/logout", &[("csrf_token", "forged")])
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // still logged in
    assert_eq!(s.get("/student").await.status, StatusCode::OK);
    // login form also protected
    let mut anon = app.client();
    anon.get("/login").await;
    let r = anon
        .post_form_raw(
            "/login",
            &[
                ("email", "student1@college.test"),
                ("password", "Student@123"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // multipart upload without token is rejected
    let r = s.post_form_raw("/student/apply", &[]).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn student_apply_validation() {
    let app = TestApp::new().await;
    let mut s = app.student(1).await;

    // to before from
    let r = apply(&mut s, "event", "", &date_in(5), &date_in(3), None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("To date must be on or after"));
    // in the past
    let r = apply(&mut s, "event", "", &date_in(-2), &date_in(1), None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("cannot be in the past"));
    // too long (11 days)
    let r = apply(&mut s, "event", "", &date_in(1), &date_in(11), None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("at most 10 days"));
    // missing dates
    let r = apply(&mut s, "event", "", "", "", None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    // proof required
    let r = apply(
        &mut s,
        "competition",
        "Hackathon",
        &date_in(1),
        &date_in(2),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("proof document is required"));
    // bad file type / wrong content
    let r = apply(
        &mut s,
        "competition",
        "H",
        &date_in(1),
        &date_in(2),
        Some(("document", "x.exe", b"MZ")),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = apply(
        &mut s,
        "competition",
        "H",
        &date_in(1),
        &date_in(2),
        Some(("document", "x.pdf", b"<html>")),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    // invalid type
    let r = apply(&mut s, "party", "", &date_in(1), &date_in(2), None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);

    // exactly 10 days is fine
    let r = apply(&mut s, "event", "Fest", &date_in(1), &date_in(10), None).await;
    let id = request_id(&r);
    // overlapping with the active request is rejected
    let r = apply(&mut s, "sports", "", &date_in(10), &date_in(12), None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("overlap"));
    // after cancelling, the dates are free again
    let r = s
        .post_form(
            &format!("/requests/{id}"),
            &format!("/student/requests/{id}/cancel"),
            &[],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let r = apply(&mut s, "sports", "", &date_in(10), &date_in(12), None).await;
    request_id(&r);
}

#[tokio::test]
async fn full_approval_flow_with_history() {
    let app = TestApp::new().await;
    let mut s = app.student(1).await;
    let r = apply(
        &mut s,
        "workshop",
        "Rust workshop",
        &date_in(2),
        &date_in(3),
        Some(("document", "proof.pdf", PDF)),
    )
    .await;
    let id = request_id(&r);
    let detail = s.get(&format!("/requests/{id}")).await;
    assert!(detail.body.contains("Pending Advisor"));
    assert!(detail.body.contains("Rust workshop"));
    // document is available to the owner through the authorized route
    let doc = s.get(&format!("/requests/{id}/document")).await;
    assert_eq!(doc.status, StatusCode::OK);
    assert_eq!(doc.bytes, PDF);
    assert_eq!(doc.headers.get("content-type").unwrap(), "application/pdf");

    let mut adv = app.advisor("cse").await;
    let q = adv.get("/approvals").await;
    assert!(q.body.contains("Student CSE 1"));
    assert!(q.body.contains("Rust workshop"));

    let mut hod = app.hod("cse").await;
    // HOD sees nothing yet and cannot act early
    assert!(
        hod.get("/approvals")
            .await
            .body
            .contains("Nothing is waiting")
    );
    let r = hod
        .post_form(
            "/approvals",
            &format!("/approvals/{id}/decide"),
            &[("action", "approve"), ("comment", "")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert!(
        s.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending Advisor")
    );

    // advisor approves
    let r = adv
        .post_form(
            "/approvals",
            &format!("/approvals/{id}/decide"),
            &[("action", "approve"), ("comment", "ok")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert!(
        s.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending HOD")
    );
    // advisor cannot act twice, and cannot cancel
    adv.post_form(
        "/approvals",
        &format!("/approvals/{id}/decide"),
        &[("action", "approve"), ("comment", "")],
    )
    .await;
    assert!(
        s.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending HOD")
    );
    // student can no longer cancel
    s.post_form("/student", &format!("/student/requests/{id}/cancel"), &[])
        .await;
    assert!(
        s.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending HOD")
    );

    // HOD queue now has it
    assert!(hod.get("/approvals").await.body.contains("Rust workshop"));
    let r = hod
        .post_form(
            "/approvals",
            &format!("/approvals/{id}/decide"),
            &[("action", "approve"), ("comment", "go ahead")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let detail = s.get(&format!("/requests/{id}")).await;
    assert!(detail.body.contains("Approved"));
    assert!(detail.body.contains("go ahead"));

    let hist = hod.get("/approvals/history").await;
    assert!(hist.body.contains("Student CSE 1"));
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM approvals WHERE request_id = $1")
        .bind(id)
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(count, 2);

    // dashboard counts
    let dash = s.get("/student").await;
    assert!(dash.body.contains("Approved"));
}

#[tokio::test]
async fn rejection_requires_comment_and_is_final() {
    let app = TestApp::new().await;
    let mut s = app.student(2).await;
    let id = request_id(&apply(&mut s, "event", "Fest", &date_in(2), &date_in(3), None).await);
    let mut adv = app.advisor("cse").await;
    adv.post_form(
        "/approvals",
        &format!("/approvals/{id}/decide"),
        &[("action", "reject"), ("comment", "  ")],
    )
    .await;
    assert!(
        s.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending Advisor")
    );
    adv.post_form(
        "/approvals",
        &format!("/approvals/{id}/decide"),
        &[("action", "reject"), ("comment", "Exam week")],
    )
    .await;
    let d = s.get(&format!("/requests/{id}")).await;
    assert!(d.body.contains("Rejected"));
    assert!(d.body.contains("Exam week"));
    // rejected requests free the dates
    request_id(&apply(&mut s, "event", "Fest 2", &date_in(2), &date_in(3), None).await);
}

#[tokio::test]
async fn ownership_and_routing_are_enforced() {
    let app = TestApp::new().await;
    let mut s1 = app.student(1).await;
    let id = request_id(
        &apply(
            &mut s1,
            "competition",
            "Cup",
            &date_in(2),
            &date_in(3),
            Some(("document", "p.pdf", PDF)),
        )
        .await,
    );

    // another student: 404 on detail, document and cancel
    let mut s2 = app.student(2).await;
    assert_eq!(
        s2.get(&format!("/requests/{id}")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        s2.get(&format!("/requests/{id}/document")).await.status,
        StatusCode::NOT_FOUND
    );
    s2.post_form("/student", &format!("/student/requests/{id}/cancel"), &[])
        .await;
    assert!(
        s1.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending Advisor")
    );
    assert!(!s2.get("/student/requests").await.body.contains("Cup"));

    // advisor / HOD of the other department: 404 and cannot decide
    let mut adv_ece = app.advisor("ece").await;
    assert_eq!(
        adv_ece.get(&format!("/requests/{id}")).await.status,
        StatusCode::NOT_FOUND
    );
    let r = adv_ece
        .post_form(
            "/approvals",
            &format!("/approvals/{id}/decide"),
            &[("action", "approve"), ("comment", "")],
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let mut hod_ece = app.hod("ece").await;
    assert_eq!(
        hod_ece.get(&format!("/requests/{id}")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        hod_ece
            .get(&format!("/requests/{id}/document"))
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // student cannot approve their own request
    let r = s1
        .post_form(
            "/student",
            &format!("/approvals/{id}/decide"),
            &[("action", "approve"), ("comment", "")],
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    // right advisor can see it; missing ids are 404
    let mut adv = app.advisor("cse").await;
    assert_eq!(
        adv.get(&format!("/requests/{id}")).await.status,
        StatusCode::OK
    );
    assert_eq!(
        adv.get("/requests/99999").await.status,
        StatusCode::NOT_FOUND
    );
    // admin can view everything
    let mut admin = app.admin().await;
    assert_eq!(
        admin.get(&format!("/requests/{id}")).await.status,
        StatusCode::OK
    );
    // admin cannot decide
    admin
        .post_form(
            "/admin/requests",
            &format!("/approvals/{id}/decide"),
            &[("action", "approve"), ("comment", "")],
        )
        .await;
    assert!(
        s1.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending Advisor")
    );
}

#[tokio::test]
async fn domain_layer_rejects_invalid_transitions_even_without_ui() {
    use od_manager::domain::access::Actor;
    use od_manager::domain::{ApprovalAction, Role};
    use od_manager::repositories::requests;

    let app = TestApp::new().await;
    let mut s = app.student(1).await;
    let id = request_id(&apply(&mut s, "event", "Fest", &date_in(2), &date_in(3), None).await);
    let user_id = |email: &'static str| {
        let pool = app.state.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE email = $1")
                .bind(email)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let hod = Actor {
        user_id: user_id("hod.cse@college.test").await,
        role: Role::Hod,
    };
    let adv = Actor {
        user_id: user_id("advisor.cse@college.test").await,
        role: Role::Advisor,
    };
    let stu = Actor {
        user_id: user_id("student1@college.test").await,
        role: Role::Student,
    };
    let pool = &app.state.pool;
    assert!(
        requests::decide(pool, id, hod, ApprovalAction::Approve, "")
            .await
            .is_err()
    );
    assert!(
        requests::decide(pool, id, adv, ApprovalAction::Reject, "")
            .await
            .is_err()
    );
    assert!(
        requests::decide(pool, id, stu, ApprovalAction::Approve, "")
            .await
            .is_err()
    );
    assert!(
        requests::decide(pool, id, adv, ApprovalAction::Cancel, "")
            .await
            .is_err()
    );
    requests::decide(pool, id, adv, ApprovalAction::Approve, "")
        .await
        .unwrap();
    assert!(
        requests::decide(pool, id, stu, ApprovalAction::Cancel, "")
            .await
            .is_err()
    );
    assert!(
        requests::decide(pool, id, adv, ApprovalAction::Approve, "")
            .await
            .is_err()
    );
    requests::decide(pool, id, hod, ApprovalAction::Reject, "no")
        .await
        .unwrap();
    assert!(
        requests::decide(pool, id, hod, ApprovalAction::Approve, "")
            .await
            .is_err()
    );
}
