#![allow(dead_code)]
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use od_manager::config::Config;
use od_manager::{app, seed};
use tower::ServiceExt;

pub struct TestApp {
    pub router: Router,
    pub state: od_manager::state::AppState,
}

/// Base URL of a throwaway PostgreSQL server for tests (TEST_DATABASE_URL).
fn test_db_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres@127.0.0.1:55432/postgres".into())
}

/// Each test gets its own schema, so tests can run in parallel against one server.
async fn fresh_schema() -> (String, String) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let base = test_db_url();
    let schema = format!(
        "t_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    );
    let mut conn = <sqlx::PgConnection as sqlx::Connection>::connect(&base)
        .await
        .expect("start the test Postgres or set TEST_DATABASE_URL");
    // schema is built only from numbers above, so it is safe to splice in
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&mut conn)
        .await
        .unwrap();
    let sep = if base.contains('?') { '&' } else { '?' };
    (
        format!("{base}{sep}options=-c%20search_path%3D{schema}"),
        schema,
    )
}

impl TestApp {
    pub async fn new() -> Self {
        Self::with(|_| {}).await
    }

    pub async fn with(tweak: impl FnOnce(&mut Config)) -> Self {
        Self::build(true, tweak).await
    }

    /// No accounts at all, like a fresh installation.
    pub async fn empty() -> Self {
        Self::build(false, |_| {}).await
    }

    /// Empty installation with a tweaked config.
    pub async fn empty_with(tweak: impl FnOnce(&mut Config)) -> Self {
        Self::build(false, tweak).await
    }

    async fn build(with_demo: bool, tweak: impl FnOnce(&mut Config)) -> Self {
        let (url, schema) = fresh_schema().await;
        let mut config = Config::for_test(url, schema);
        config.login_burst = 1000;
        tweak(&mut config);
        let state = app::build_state(config).await.unwrap();
        if with_demo {
            seed::run(&state.pool).await.unwrap();
        }
        let router = app::build_router(state.clone()).await.unwrap();
        TestApp {
            router,
            state,
        }
    }

    pub fn client(&self) -> Client {
        Client {
            router: self.router.clone(),
            cookie: None,
            home: String::new(),
        }
    }

    pub async fn login(&self, email: &str, password: &str) -> Client {
        let mut c = self.client();
        let res = c.login(email, password).await;
        assert_eq!(
            res.status,
            StatusCode::SEE_OTHER,
            "login failed for {email}"
        );
        c.home = res.location.clone().unwrap();
        c
    }

    pub async fn student(&self, n: u32) -> Client {
        self.login(&format!("student{n}@college.test"), seed::STUDENT_PASSWORD)
            .await
    }
    pub async fn advisor(&self, dept: &str) -> Client {
        self.login(
            &format!("advisor.{dept}@college.test"),
            seed::STAFF_PASSWORD,
        )
        .await
    }
    pub async fn hod(&self, dept: &str) -> Client {
        self.login(&format!("hod.{dept}@college.test"), seed::STAFF_PASSWORD)
            .await
    }
    pub async fn admin(&self) -> Client {
        self.login(seed::ADMIN_EMAIL, seed::ADMIN_PASSWORD).await
    }
}

pub struct Resp {
    pub status: StatusCode,
    pub location: Option<String>,
    pub body: String,
    pub bytes: Vec<u8>,
    pub headers: axum::http::HeaderMap,
}

pub struct Client {
    router: Router,
    cookie: Option<String>,
    pub home: String,
}

impl Client {
    async fn send(&mut self, mut req: Request<Body>) -> Resp {
        if let Some(c) = &self.cookie {
            req.headers_mut().insert(header::COOKIE, c.parse().unwrap());
        }
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        for v in headers.get_all(header::SET_COOKIE) {
            let s = v.to_str().unwrap();
            if s.starts_with("od_session=") {
                self.cookie = Some(s.split(';').next().unwrap().to_string());
            }
        }
        let location = headers
            .get(header::LOCATION)
            .map(|v| v.to_str().unwrap().to_string());
        let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        Resp {
            status,
            location,
            body: String::from_utf8_lossy(&bytes).to_string(),
            bytes,
            headers,
        }
    }

    pub async fn get(&mut self, path: &str) -> Resp {
        self.send(
            Request::builder()
                .method(Method::GET)
                .uri(path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// Fetches a page and extracts the CSRF token embedded in its forms.
    pub async fn token_from(&mut self, path: &str) -> String {
        let r = self.get(path).await;
        extract_token(&r.body).unwrap_or_else(|| panic!("no csrf token on {path}: {}", r.body))
    }

    pub async fn post_form_raw(&mut self, path: &str, fields: &[(&str, &str)]) -> Resp {
        let body = serde_urlencoded::to_string(fields).unwrap();
        self.send(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
    }

    /// POST with a valid CSRF token taken from `token_page`.
    pub async fn post_form(
        &mut self,
        token_page: &str,
        path: &str,
        fields: &[(&str, &str)],
    ) -> Resp {
        let token = self.token_from(token_page).await;
        let mut all: Vec<(&str, &str)> = fields.to_vec();
        all.push(("csrf_token", &token));
        self.post_form_raw(path, &all).await
    }

    pub async fn login(&mut self, email: &str, password: &str) -> Resp {
        self.post_form(
            "/login",
            "/login",
            &[("email", email), ("password", password)],
        )
        .await
    }

    pub async fn post_multipart(
        &mut self,
        token_page: &str,
        path: &str,
        fields: &[(&str, &str)],
        file: Option<(&str, &str, &[u8])>,
    ) -> Resp {
        let token = self.token_from(token_page).await;
        let boundary = "----odtestboundary";
        let mut body: Vec<u8> = Vec::new();
        for (k, v) in fields {
            body.extend(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n"
                )
                .as_bytes(),
            );
        }
        if let Some((field, name, bytes)) = file {
            body.extend(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend(bytes);
            body.extend(b"\r\n");
        }
        body.extend(format!("--{boundary}--\r\n").as_bytes());
        let uri = format!("{path}?csrf_token={token}");
        self.send(
            Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(Body::from(body))
                .unwrap(),
        )
        .await
    }
}

pub fn extract_token(html: &str) -> Option<String> {
    let marker = "name=\"csrf_token\" value=\"";
    let start = html.find(marker)? + marker.len();
    let end = html[start..].find('"')? + start;
    Some(html[start..end].to_string())
}

pub fn date_in(days: i64) -> String {
    (chrono::Local::now().date_naive() + chrono::Duration::days(days)).to_string()
}

/// Minimal valid PDF header.
pub const PDF: &[u8] = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF";

/// Submits an OD request as the given (logged-in) student and returns the response.
pub async fn apply(
    c: &mut Client,
    od_type: &str,
    event: &str,
    from: &str,
    to: &str,
    file: Option<(&str, &str, &[u8])>,
) -> Resp {
    c.post_multipart(
        "/student/apply",
        "/student/apply",
        &[
            ("od_type", od_type),
            ("event_name", event),
            ("reason", "Representing the college"),
            ("from_date", from),
            ("to_date", to),
        ],
        file,
    )
    .await
}

/// Extracts the request id from the redirect `/requests/{id}`.
pub fn request_id(r: &Resp) -> i64 {
    assert_eq!(r.status, StatusCode::SEE_OTHER, "body: {}", r.body);
    r.location
        .as_ref()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}
