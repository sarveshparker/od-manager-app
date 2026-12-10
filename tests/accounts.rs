mod common;
use axum::http::StatusCode;
use common::*;

async fn user_id(app: &TestApp, email: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(&app.state.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn first_run_setup_creates_the_admin_once() {
    let app = TestApp::empty().await;
    let mut c = app.client();
    // everything funnels to /setup on an empty installation
    assert_eq!(c.get("/login").await.location.as_deref(), Some("/setup"));
    assert_eq!(c.get("/register").await.location.as_deref(), Some("/setup"));
    assert_eq!(c.get("/setup").await.status, StatusCode::OK);

    let r = c
        .post_form(
            "/setup",
            "/setup",
            &[
                ("name", "A"),
                ("email", "boss@school.test"),
                ("password", "short"),
                ("confirm_password", "short"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = c
        .post_form(
            "/setup",
            "/setup",
            &[
                ("name", "A"),
                ("email", "boss@school.test"),
                ("password", "LongEnough1"),
                ("confirm_password", "different"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body.contains("do not match"));
    let r = c
        .post_form(
            "/setup",
            "/setup",
            &[
                ("name", "Boss"),
                ("email", "boss@school.test"),
                ("password", "LongEnough1"),
                ("confirm_password", "LongEnough1"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(c.get("/admin/users").await.status, StatusCode::OK);

    // once an account exists, setup is gone
    let mut other = app.client();
    assert_eq!(other.get("/setup").await.status, StatusCode::NOT_FOUND);
    assert_eq!(other.get("/login").await.status, StatusCode::OK);
    // no demo accounts exist
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn register_requires_admin_approval() {
    let app = TestApp::new().await;
    let mut anon = app.client();
    assert_eq!(anon.get("/register").await.status, StatusCode::OK);

    let good = [
        ("name", "Prof Rao"),
        ("email", "rao@school.test"),
        ("password", "Password1"),
        ("confirm_password", "Password1"),
        ("role", "advisor"),
        ("department_id", "1"),
    ];
    // validation: mismatch, bad email, missing department, unknown role, duplicate email
    let mut bad = good.to_vec();
    bad[3] = ("confirm_password", "nope");
    assert_eq!(
        anon.post_form("/register", "/register", &bad).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut bad = good.to_vec();
    bad[1] = ("email", "not-an-email");
    assert_eq!(
        anon.post_form("/register", "/register", &bad).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut bad = good.to_vec();
    bad[5] = ("department_id", "");
    assert_eq!(
        anon.post_form("/register", "/register", &bad).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut bad = good.to_vec();
    bad[4] = ("role", "admin");
    assert_eq!(
        anon.post_form("/register", "/register", &bad).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut dup = good.to_vec();
    dup[1] = ("email", "advisor.cse@college.test");
    assert_eq!(
        anon.post_form("/register", "/register", &dup).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let r = anon.post_form("/register", "/register", &good).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.location.as_deref(), Some("/login"));

    // cannot log in yet, even with the right password
    let mut c = app.client();
    let r = c.login("rao@school.test", "Password1").await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.body.contains("waiting for admin approval"));
    // wrong password does not reveal the account state
    let r = app.client().login("rao@school.test", "wrong").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // only admins see and can act on pending accounts
    let id = user_id(&app, "rao@school.test").await;
    let mut student = app.student(1).await;
    assert_eq!(
        student
            .post_form("/student", &format!("/admin/users/{id}/approve"), &[])
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let mut admin = app.admin().await;
    assert!(
        admin
            .get("/admin/users")
            .await
            .body
            .contains("Waiting for approval")
    );
    assert_eq!(
        admin
            .post_form("/admin/users", &format!("/admin/users/{id}/approve"), &[])
            .await
            .status,
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        app.client()
            .login("rao@school.test", "Password1")
            .await
            .status,
        StatusCode::SEE_OTHER
    );

    // rejecting blocks login again
    admin
        .post_form("/admin/users", &format!("/admin/users/{id}/reject"), &[])
        .await;
    let r = app.client().login("rao@school.test", "Password1").await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.body.contains("not approved"));
    // an unknown decision is a 404
    assert_eq!(
        admin
            .post_form("/admin/users", &format!("/admin/users/{id}/explode"), &[])
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn registered_hod_and_advisor_run_the_workflow() {
    let app = TestApp::empty().await;
    let mut admin = app.client();
    admin
        .post_form(
            "/setup",
            "/setup",
            &[
                ("name", "Boss"),
                ("email", "boss@school.test"),
                ("password", "LongEnough1"),
                ("confirm_password", "LongEnough1"),
            ],
        )
        .await;
    admin
        .post_form(
            "/admin/departments",
            "/admin/departments",
            &[("name", "Maths"), ("hod_user_id", "")],
        )
        .await;

    let reg = |name: &'static str, email: &'static str, role: &'static str| {
        let mut c = app.client();
        async move {
            let r = c
                .post_form(
                    "/register",
                    "/register",
                    &[
                        ("name", name),
                        ("email", email),
                        ("password", "Password1"),
                        ("confirm_password", "Password1"),
                        ("role", role),
                        ("department_id", "1"),
                    ],
                )
                .await;
            assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
        }
    };
    reg("Dr Hod", "hod@school.test", "hod").await;
    reg("Prof Adv", "adv@school.test", "advisor").await;
    for email in ["hod@school.test", "adv@school.test"] {
        let id = user_id(&app, email).await;
        admin
            .post_form("/admin/users", &format!("/admin/users/{id}/approve"), &[])
            .await;
    }
    // approving the HOD filled the empty HOD seat
    let hod_id = user_id(&app, "hod@school.test").await;
    let seat: Option<i64> = sqlx::query_scalar("SELECT hod_user_id FROM departments WHERE id = 1")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(seat, Some(hod_id));

    // admin adds a student under that advisor
    let adv_id = user_id(&app, "adv@school.test").await.to_string();
    admin
        .post_form(
            "/admin/students/new",
            "/admin/students",
            &[
                ("name", "Stu"),
                ("email", "stu@school.test"),
                ("password", "Password1"),
                ("roll_no", "M1"),
                ("department_id", "1"),
                ("year", "2"),
                ("section", "A"),
                ("advisor_user_id", &adv_id),
            ],
        )
        .await;
    let mut stu = app.client();
    assert_eq!(
        stu.login("stu@school.test", "Password1").await.status,
        StatusCode::SEE_OTHER
    );
    let id = request_id(&apply(&mut stu, "event", "Quiz", &date_in(2), &date_in(3), None).await);

    let mut adv = app.client();
    adv.login("adv@school.test", "Password1").await;
    assert!(adv.get("/approvals").await.body.contains("Quiz"));
    adv.post_form(
        "/approvals",
        &format!("/approvals/{id}/decide"),
        &[("action", "approve"), ("comment", "")],
    )
    .await;
    let mut hod = app.client();
    hod.login("hod@school.test", "Password1").await;
    hod.post_form(
        "/approvals",
        &format!("/approvals/{id}/decide"),
        &[("action", "approve"), ("comment", "")],
    )
    .await;
    assert!(
        stu.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Approved")
    );
}

#[tokio::test]
async fn class_representative_prechecks_requests() {
    let app = TestApp::new().await;
    // register a CR (CSE, year 3, section A, same class as seeded students 1-5)
    let adv_id = user_id(&app, "advisor.cse@college.test").await.to_string();
    let mut anon = app.client();
    let r = anon
        .post_form(
            "/register",
            "/register",
            &[
                ("name", "Cara CR"),
                ("email", "cara@school.test"),
                ("password", "Password1"),
                ("confirm_password", "Password1"),
                ("role", "cr"),
                ("department_id", "1"),
                ("roll_no", "21CSE900"),
                ("year", "3"),
                ("section", "A"),
                ("advisor_user_id", &adv_id),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER, "{}", r.body);
    // roll number must be unique and required for CRs
    let r = anon
        .post_form(
            "/register",
            "/register",
            &[
                ("name", "X"),
                ("email", "x@school.test"),
                ("password", "Password1"),
                ("confirm_password", "Password1"),
                ("role", "cr"),
                ("department_id", "1"),
                ("roll_no", "21CSE900"),
                ("year", "3"),
                ("section", "A"),
            ],
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        app.client()
            .login("cara@school.test", "Password1")
            .await
            .status
            == StatusCode::FORBIDDEN
    );

    let mut admin = app.admin().await;
    let cara = user_id(&app, "cara@school.test").await;
    admin
        .post_form("/admin/users", &format!("/admin/users/{cara}/approve"), &[])
        .await;
    let mut cr = app.client();
    assert_eq!(
        cr.login("cara@school.test", "Password1").await.status,
        StatusCode::SEE_OTHER
    );
    assert_eq!(cr.get("/cr").await.status, StatusCode::OK);
    assert!(cr.get("/cr").await.body.contains("No classmate requests"));

    // classmate (student1) and a different-section student (made by admin) apply
    let mut s1 = app.student(1).await;
    let id = request_id(&apply(&mut s1, "event", "Fest", &date_in(2), &date_in(3), None).await);
    let mut s6 = app.student(6).await; // other department
    let other = request_id(
        &apply(
            &mut s6,
            "event",
            "Other dept",
            &date_in(2),
            &date_in(3),
            None,
        )
        .await,
    );

    let q = cr.get("/cr").await.body;
    assert!(q.contains("Fest") && !q.contains("Other dept"));
    // CR can open the classmate's request, but not another class's
    assert_eq!(
        cr.get(&format!("/requests/{id}")).await.status,
        StatusCode::OK
    );
    assert_eq!(
        cr.get(&format!("/requests/{other}")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        cr.post_form(
            "/cr",
            &format!("/cr/{other}/recommend"),
            &[("verdict", "recommend"), ("comment", "")]
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );

    // a negative verdict needs a comment
    cr.post_form(
        "/cr",
        &format!("/cr/{id}/recommend"),
        &[("verdict", "not_recommend"), ("comment", "")],
    )
    .await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recommendations")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
    let r = cr
        .post_form(
            "/cr",
            &format!("/cr/{id}/recommend"),
            &[("verdict", "recommend"), ("comment", "Genuine event")],
        )
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    // changing the verdict replaces the earlier one
    cr.post_form(
        "/cr",
        &format!("/cr/{id}/recommend"),
        &[
            ("verdict", "recommend"),
            ("comment", "Confirmed with organisers"),
        ],
    )
    .await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recommendations")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);

    // the advisor sees it, and the request status is untouched (advisor still decides)
    let mut adv = app.advisor("cse").await;
    let q = adv.get("/approvals").await.body;
    assert!(q.contains("Confirmed with organisers") && q.contains("Cara CR"));
    assert!(
        s1.get(&format!("/requests/{id}"))
            .await
            .body
            .contains("Pending Advisor")
    );

    // CRs cannot recommend their own request, nor a request already past the advisor
    let own = request_id(
        &apply(
            &mut cr,
            "sports",
            "My match",
            &date_in(20),
            &date_in(21),
            None,
        )
        .await,
    );
    cr.post_form(
        "/cr",
        &format!("/cr/{own}/recommend"),
        &[("verdict", "recommend"), ("comment", "")],
    )
    .await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recommendations WHERE request_id = $1")
        .bind(own)
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
    adv.post_form(
        "/approvals",
        &format!("/approvals/{id}/decide"),
        &[("action", "approve"), ("comment", "")],
    )
    .await;
    cr.post_form(
        "/cr",
        &format!("/cr/{id}/recommend"),
        &[("verdict", "not_recommend"), ("comment", "late")],
    )
    .await;
    let v: String = sqlx::query_scalar("SELECT verdict FROM recommendations WHERE request_id = $1")
        .bind(id)
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert_eq!(v, "recommend");

    // ordinary students are not class reps: no queue, no recommending, cannot see classmates' requests
    let mut s2 = app.student(2).await;
    assert_eq!(s2.get("/cr").await.status, StatusCode::FORBIDDEN);
    assert_eq!(
        s2.get(&format!("/requests/{id}")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        s2.post_form(
            "/student",
            &format!("/cr/{id}/recommend"),
            &[("verdict", "recommend"), ("comment", "")]
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    // an admin can promote a student to CR
    let sid: i64 = sqlx::query_scalar("SELECT id FROM students WHERE roll_no = '21CSE002'")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    admin
        .post_form("/admin/students", &format!("/admin/students/{sid}/cr"), &[])
        .await;
    assert_eq!(s2.get("/cr").await.status, StatusCode::OK);
}
