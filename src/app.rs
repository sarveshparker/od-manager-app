use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit};
use axum::http::Method;
use axum::middleware;
use axum::routing::{get, post};
use tower_governor::GovernorLayer;
use tower_governor::errors::GovernorError;
use tower_governor::governor::GovernorConfigBuilder;
use tower_governor::key_extractor::KeyExtractor;
use tower_http::trace::TraceLayer;
use tower_sessions::cookie::{SameSite, time::Duration};
use tower_sessions::{Expiry, SessionManagerLayer};
use tower_sessions_sqlx_store::PostgresStore;

use crate::auth::csrf;
use crate::config::Config;
use crate::handlers::{admin, approver, auth as auth_h, cr, index, register, requests, student};
use crate::mailer::Mailer;
use crate::state::AppState;
use crate::{db, templates};

/// Rate-limit key: peer IP. Falls back to loopback when there is no socket (in-memory tests).
#[derive(Clone)]
struct PeerIpOrLocal {
    /// Behind a trusted reverse proxy (production hosting) use the address the proxy appended
    /// to X-Forwarded-For; otherwise the proxy's own IP would be shared by every visitor.
    trust_proxy: bool,
}

impl KeyExtractor for PeerIpOrLocal {
    type Key = IpAddr;

    fn extract<T>(&self, req: &axum::http::Request<T>) -> Result<Self::Key, GovernorError> {
        if self.trust_proxy
            && let Some(ip) = req
                .headers()
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit(',').next())
                .and_then(|v| v.trim().parse::<IpAddr>().ok())
        {
            return Ok(ip);
        }
        Ok(req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip())
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)))
    }
}

pub async fn build_state(config: Config) -> Result<AppState, Box<dyn std::error::Error>> {
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    Ok(AppState {
        pool,
        tera: Arc::new(templates::build()?),
        mailer: Arc::new(Mailer::new(config.smtp.as_ref())),
        config: Arc::new(config),
    })
}

pub async fn build_router(state: AppState) -> Result<Router, Box<dyn std::error::Error>> {
    let store = PostgresStore::new(state.pool.clone())
        .with_schema_name(&state.config.session_schema)
        .map_err(|e| e.to_string())?;
    store.migrate().await?;
    let session_layer = SessionManagerLayer::new(store)
        .with_name("od_session")
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        .with_secure(state.config.production)
        .with_expiry(Expiry::OnInactivity(Duration::hours(8)));

    let governor = GovernorConfigBuilder::default()
        .key_extractor(PeerIpOrLocal {
            trust_proxy: state.config.production,
        })
        .per_second(12)
        .burst_size(state.config.login_burst)
        .methods(vec![Method::POST])
        .finish()
        .ok_or("invalid rate limit configuration")?;
    // Login, sign-up and first-run setup share one per-IP limiter.
    let limited_posts = Router::new()
        .route("/login", post(auth_h::login_submit))
        .route("/register", post(register::register_submit))
        .route("/setup", post(register::setup_submit))
        .layer(GovernorLayer::new(Arc::new(governor)));

    let upload_limit = DefaultBodyLimit::max(6 * 1024 * 1024);
    let router = Router::new()
        .route("/", get(index))
        .route("/login", get(auth_h::login_form))
        .route("/logout", post(auth_h::logout))
        .route("/register", get(register::register_form))
        .route("/setup", get(register::setup_form))
        // class representative
        .route("/cr", get(cr::class_queue))
        .route("/cr/{id}/recommend", post(cr::recommend))
        // student
        .route("/student", get(student::dashboard))
        .route(
            "/student/apply",
            get(student::apply_form)
                .post(student::apply_submit)
                .layer(upload_limit),
        )
        .route("/student/requests", get(student::my_requests))
        .route("/student/requests/{id}/cancel", post(requests::cancel))
        // shared
        .route("/requests/{id}", get(requests::detail))
        .route("/requests/{id}/document", get(requests::document))
        // advisor / HOD
        .route("/approvals", get(approver::queue))
        .route("/approvals/history", get(approver::history))
        .route("/approvals/{id}/decide", post(approver::decide))
        // admin
        .route(
            "/admin/users",
            get(admin::users_list).post(admin::user_create),
        )
        .route("/admin/users/new", get(admin::user_new))
        .route("/admin/users/{id}/edit", get(admin::user_edit))
        .route("/admin/users/{id}", post(admin::user_update))
        .route("/admin/users/{id}/toggle", post(admin::user_toggle))
        .route("/admin/users/{id}/{decision}", post(admin::user_review))
        .route("/admin/students/{id}/cr", post(admin::student_toggle_cr))
        .route(
            "/admin/users/{id}/reset-password",
            post(admin::user_reset_password),
        )
        .route(
            "/admin/departments",
            get(admin::departments_list).post(admin::department_create),
        )
        .route("/admin/departments/{id}", post(admin::department_update))
        .route(
            "/admin/students",
            get(admin::students_list).post(admin::student_create),
        )
        .route("/admin/students/new", get(admin::student_new))
        .route("/admin/students/import", get(admin::import_form))
        .route(
            "/admin/students/import/preview",
            post(admin::import_preview).layer(upload_limit),
        )
        .route(
            "/admin/students/import/confirm",
            post(admin::import_confirm),
        )
        .route("/admin/students/{id}/edit", get(admin::student_edit))
        .route("/admin/students/{id}", post(admin::student_update))
        .route("/admin/requests", get(admin::all_requests))
        .route("/admin/reports", get(admin::reports_page))
        .route("/admin/reports/export", get(admin::reports_export))
        .merge(limited_posts)
        // Only ./static is served directly; uploads go through an authorized route.
        .route("/static/app.css", get(|| async { asset("text/css; charset=utf-8", include_str!("../public/static/app.css")) }))
        .route("/static/app.js", get(|| async { asset("application/javascript; charset=utf-8", include_str!("../public/static/app.js")) }))
        .with_state(state)
        .layer(middleware::from_fn(csrf::guard))
        .layer(session_layer)
        .layer(middleware::from_fn(security_headers))
        .layer(TraceLayer::new_for_http());
    Ok(router)
}

/// Static assets are compiled into the binary so they work on hosts without a file system layout
/// (such as Vercel). Browsers revalidate them, so a new deploy shows at once.
fn asset(content_type: &'static str, body: &'static str) -> impl axum::response::IntoResponse {
    (
        [
            (axum::http::header::CONTENT_TYPE, content_type),
            (axum::http::header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
}

/// Browser hardening headers on every response (clickjacking, MIME sniffing, injected scripts, referrers).
async fn security_headers(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::http::{HeaderName, HeaderValue};
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    let set = |h: &mut axum::http::HeaderMap, k: &'static str, v: &'static str| {
        h.insert(HeaderName::from_static(k), HeaderValue::from_static(v));
    };
    set(h, "x-content-type-options", "nosniff");
    set(h, "x-frame-options", "DENY");
    set(h, "referrer-policy", "same-origin");
    set(h, "permissions-policy", "camera=(), microphone=(), geolocation=()");
    set(h, "cross-origin-opener-policy", "same-origin");
    set(
        h,
        "content-security-policy",
        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net https://fonts.googleapis.com; font-src https://fonts.gstatic.com https://cdn.jsdelivr.net; img-src 'self' data:; frame-ancestors 'none'; form-action 'self'; base-uri 'self'; object-src 'none'",
    );
    res
}
