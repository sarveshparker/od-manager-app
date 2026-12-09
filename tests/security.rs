mod common;
use axum::http::StatusCode;
use common::*;

#[tokio::test]
async fn login_is_rate_limited() {
    let app = TestApp::with(|c| c.login_burst = 3).await;
    let mut c = app.client();
    let mut statuses = vec![];
    for _ in 0..6 {
        statuses.push(c.login("student1@college.test", "nope").await.status);
    }
    assert!(
        statuses.contains(&StatusCode::TOO_MANY_REQUESTS),
        "{statuses:?}"
    );
    assert_eq!(statuses[0], StatusCode::UNAUTHORIZED);
    // GET /login is not limited
    assert_eq!(c.get("/login").await.status, StatusCode::OK);
}

#[tokio::test]
async fn session_cookie_flags() {
    let app = TestApp::new().await;
    let mut c = app.client();
    let r = c.get("/login").await;
    let cookie = r
        .headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Lax"), "{cookie}");
    assert!(!cookie.contains("Secure"), "{cookie}");

    let prod = TestApp::with(|c| c.production = true).await;
    let r = prod.client().get("/login").await;
    let cookie = r
        .headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("Secure"), "{cookie}");
}

#[tokio::test]
async fn uploads_are_not_served_directly() {
    let app = TestApp::new().await;
    let mut s = app.student(1).await;
    let id = request_id(
        &apply(
            &mut s,
            "workshop",
            "W",
            &date_in(2),
            &date_in(3),
            Some(("document", "p.pdf", PDF)),
        )
        .await,
    );
    let name: String = sqlx::query_scalar("SELECT document_path FROM od_requests WHERE id = ?")
        .bind(id)
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    // stored under a random name, not the user's file name
    assert!(!name.contains("p.pdf") && name.ends_with(".pdf"));
    let mut anon = app.client();
    for path in [
        format!("/uploads/{name}"),
        format!("/static/{name}"),
        format!("/static/../uploads/{name}"),
    ] {
        assert_eq!(
            anon.get(&path).await.status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    // anonymous access to the authorized route redirects to login
    assert_eq!(
        anon.get(&format!("/requests/{id}/document")).await.status,
        StatusCode::SEE_OTHER
    );
}

#[tokio::test]
async fn user_data_is_html_escaped() {
    let app = TestApp::new().await;
    let mut s = app.student(1).await;
    let evil = "<script>alert(1)</script>";
    let id = request_id(&apply(&mut s, "event", evil, &date_in(2), &date_in(3), None).await);
    let body = s.get(&format!("/requests/{id}")).await.body;
    assert!(!body.contains(evil));
    assert!(body.contains("&lt;script&gt;"));
    assert!(!s.get("/student/requests").await.body.contains(evil));
}

#[tokio::test]
async fn deactivated_users_cannot_log_in_or_continue() {
    let app = TestApp::new().await;
    let mut s = app.student(3).await;
    assert_eq!(s.get("/student").await.status, StatusCode::OK);
    let mut admin = app.admin().await;
    let uid: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'student3@college.test'")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    let r = admin
        .post_form("/admin/users", &format!("/admin/users/{uid}/toggle"), &[])
        .await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(s.get("/student").await.status, StatusCode::SEE_OTHER);
    let mut again = app.client();
    assert_eq!(
        again
            .login("student3@college.test", "Student@123")
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn sql_injection_attempts_are_harmless() {
    let app = TestApp::new().await;
    let mut c = app.client();
    let r = c.login("' OR 1=1 --", "x").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let mut admin = app.admin().await;
    let r = admin
        .get(
            "/admin/requests?status=x'%3B%20DROP%20TABLE%20users%3B--&department_id=1%20OR%201%3D1",
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&app.state.pool)
        .await
        .unwrap();
    assert!(n > 0);
}
