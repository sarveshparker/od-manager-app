mod common;
use axum::http::StatusCode;
use common::*;

#[tokio::test]
async fn admin_pages_render_and_are_admin_only() {
    let app = TestApp::new().await;
    let mut a = app.admin().await;
    for p in [
        "/admin/users",
        "/admin/users/new",
        "/admin/departments",
        "/admin/students",
        "/admin/students/new",
        "/admin/students/import",
        "/admin/requests",
        "/admin/reports",
    ] {
        assert_eq!(a.get(p).await.status, StatusCode::OK, "{p}");
    }
    for who in [
        app.student(1).await,
        app.advisor("cse").await,
        app.hod("cse").await,
    ] {
        let mut c = who;
        for p in [
            "/admin/users",
            "/admin/departments",
            "/admin/students",
            "/admin/requests",
            "/admin/reports",
            "/admin/reports/export",
        ] {
            assert_eq!(c.get(p).await.status, StatusCode::FORBIDDEN, "{p}");
        }
        let r = c
            .post_form_raw("/admin/users", &[("csrf_token", "x")])
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
    }
    assert!(
        a.get("/admin/users")
            .await
            .body
            .contains("advisor.cse@college.test")
    );
}

#[tokio::test]
async fn user_management() {
    let app = TestApp::new().await;
    let mut a = app.admin().await;
    let r = a
        .post_form(
            "/admin/users/new",
            "/admin/users",
            &[
                ("name", "New Advisor"),
                ("email", "new.adv@college.test"),
                ("password", "Password1"),
                ("role", "advisor"),
                ("department_id", "1"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    // new user can log in
    let mut n = app.client();
    assert_eq!(
        n.login("new.adv@college.test", "Password1").await.status,
        StatusCode::SEE_OTHER
    );
    // duplicate email and weak password and bad email
    let r = a
        .post_form(
            "/admin/users/new",
            "/admin/users",
            &[
                ("name", "Dup"),
                ("email", "new.adv@college.test"),
                ("password", "Password1"),
                ("role", "advisor"),
                ("department_id", "1"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("already exists"));
    let r = a
        .post_form(
            "/admin/users/new",
            "/admin/users",
            &[
                ("name", "X"),
                ("email", "x@college.test"),
                ("password", "short"),
                ("role", "admin"),
                ("department_id", ""),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = a
        .post_form(
            "/admin/users/new",
            "/admin/users",
            &[
                ("name", "X"),
                ("email", "not-an-email"),
                ("password", "Password1"),
                ("role", "admin"),
                ("department_id", ""),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    // students cannot be created through the staff form
    let r = a
        .post_form(
            "/admin/users/new",
            "/admin/users",
            &[
                ("name", "X"),
                ("email", "s@college.test"),
                ("password", "Password1"),
                ("role", "student"),
                ("department_id", "1"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);

    // reset password
    let uid: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'new.adv@college.test'")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    let r = a
        .post_form(
            &format!("/admin/users/{uid}/edit"),
            &format!("/admin/users/{uid}/reset-password"),
            &[("new_password", "BrandNew99")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(
        app.client()
            .login("new.adv@college.test", "Password1")
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.client()
            .login("new.adv@college.test", "BrandNew99")
            .await
            .status,
        StatusCode::SEE_OTHER
    );
    // edit
    let r = a
        .post_form(
            &format!("/admin/users/{uid}/edit"),
            &format!("/admin/users/{uid}"),
            &[
                ("name", "Renamed"),
                ("email", "new.adv@college.test"),
                ("role", "advisor"),
                ("department_id", "2"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert!(a.get("/admin/users").await.body.contains("Renamed"));
    // cannot deactivate self
    let me: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@college.test'")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    a.post_form("/admin/users", &format!("/admin/users/{me}/toggle"), &[])
        .await;
    assert_eq!(a.get("/admin/users").await.status, StatusCode::OK);
}

#[tokio::test]
async fn department_and_student_management() {
    let app = TestApp::new().await;
    let mut a = app.admin().await;
    let r = a
        .post_form(
            "/admin/departments",
            "/admin/departments",
            &[("name", "Mechanical"), ("hod_user_id", "")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert!(
        a.get("/admin/departments")
            .await
            .body
            .contains("Mechanical")
    );
    // duplicate name is reported, not a crash
    a.post_form(
        "/admin/departments",
        "/admin/departments",
        &[("name", "Mechanical"), ("hod_user_id", "")],
    )
    .await;
    assert!(
        a.get("/admin/departments")
            .await
            .body
            .contains("already exists")
    );

    let dept: i64 = sqlx::query_scalar("SELECT id FROM departments WHERE name = 'Mechanical'")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    let dept = dept.to_string();
    let r = a
        .post_form(
            "/admin/students/new",
            "/admin/students",
            &[
                ("name", "New Kid"),
                ("email", "kid@college.test"),
                ("password", "Password1"),
                ("roll_no", "22MEC001"),
                ("department_id", &dept),
                ("year", "2"),
                ("section", "B"),
                ("advisor_user_id", ""),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert!(a.get("/admin/students").await.body.contains("22MEC001"));
    let r = a
        .post_form(
            "/admin/students/new",
            "/admin/students",
            &[
                ("name", "Again"),
                ("email", "kid2@college.test"),
                ("password", "Password1"),
                ("roll_no", "22MEC001"),
                ("department_id", &dept),
                ("year", "2"),
                ("section", "B"),
                ("advisor_user_id", ""),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("roll number already exists"));
    // new student logs in (no advisor yet) and sees the dashboard
    let mut kid = app.client();
    assert_eq!(
        kid.login("kid@college.test", "Password1").await.status,
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn csv_import_preview_and_confirm() {
    let app = TestApp::new().await;
    let mut a = app.admin().await;
    let csv = "name,email,roll_no,department,year,section,advisor_email\n\
               Ann,ann@college.test,22CSE101,Computer Science,2,A,advisor.cse@college.test\n\
               Bob,bob@college.test,22CSE102,computer science,2,A,\n\
               Dup,student1@college.test,22CSE103,Computer Science,2,A,\n\
               Rollclash,rc@college.test,21CSE001,Computer Science,2,A,\n\
               Nodept,nd@college.test,22XXX1,Astrology,2,A,\n\
               Badyear,by@college.test,22CSE104,Computer Science,9,A,\n\
               Bademail,not-an-email,22CSE105,Computer Science,2,A,\n\
               Badadv,ba@college.test,22CSE106,Computer Science,2,A,nobody@college.test\n";
    let r = a
        .post_multipart(
            "/admin/students/import",
            "/admin/students/import/preview",
            &[],
            Some(("file", "s.csv", csv.as_bytes())),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert!(r.body.contains("2 valid"), "{}", r.body);
    assert!(r.body.contains("6 with errors"));
    assert!(r.body.contains("Email already registered"));
    assert!(r.body.contains("Roll number already exists"));
    assert!(r.body.contains("Unknown department"));
    // nothing written yet
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM students")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(n, 10);

    let r = a
        .post_form(
            "/admin/students/import",
            "/admin/students/import/confirm",
            &[],
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body.contains("ann@college.test"));
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM students")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(n, 12);
    // confirming again imports nothing
    let r = a
        .post_form(
            "/admin/students/import",
            "/admin/students/import/confirm",
            &[],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);

    // missing columns
    let r = a
        .post_multipart(
            "/admin/students/import",
            "/admin/students/import/preview",
            &[],
            Some(("file", "s.csv", b"name,email\nA,a@b.c\n")),
        )
        .await;
    assert!(r.body.contains("Missing column: roll_no"));
    // no file
    let r = a
        .post_multipart(
            "/admin/students/import",
            "/admin/students/import/preview",
            &[],
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn all_requests_filters_and_reports() {
    let app = TestApp::new().await;
    let mut s1 = app.student(1).await; // CSE
    let mut s6 = app.student(6).await; // ECE
    let a1 = request_id(&apply(&mut s1, "event", "Fest", &date_in(2), &date_in(3), None).await);
    request_id(&apply(&mut s6, "sports", "Match", &date_in(2), &date_in(3), None).await);
    let mut adv = app.advisor("cse").await;
    adv.post_form(
        "/approvals",
        &format!("/approvals/{a1}/decide"),
        &[("action", "reject"), ("comment", "no")],
    )
    .await;

    let mut a = app.admin().await;
    let all = a.get("/admin/requests").await.body;
    assert!(all.contains("Fest") && all.contains("Match"));
    let rej = a.get("/admin/requests?status=rejected").await.body;
    assert!(rej.contains("Fest") && !rej.contains("Match"));
    let ece = a.get("/admin/requests?department_id=2").await.body;
    assert!(ece.contains("Match") && !ece.contains("Fest"));
    let sports = a.get("/admin/requests?od_type=sports").await.body;
    assert!(sports.contains("Match") && !sports.contains("Fest"));
    let range = a
        .get(&format!(
            "/admin/requests?from={}&to={}",
            date_in(40),
            date_in(50)
        ))
        .await
        .body;
    assert!(range.contains("No requests match"));
    let in_range = a
        .get(&format!(
            "/admin/requests?from={}&to={}",
            date_in(0),
            date_in(5)
        ))
        .await
        .body;
    assert!(in_range.contains("Fest"));

    let rep = a.get("/admin/reports").await.body;
    assert!(rep.contains("Computer Science") && rep.contains("Electronics"));
    let csv = a.get("/admin/reports/export").await;
    assert_eq!(csv.status, StatusCode::OK);
    assert!(
        csv.headers
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/csv")
    );
    assert!(csv.body.starts_with("dimension,label,count"));
    assert!(csv.body.contains("department,Computer Science,1"));
    assert!(csv.body.contains("type,sports,1"));
    assert!(csv.body.contains("status,rejected,1"));
}
