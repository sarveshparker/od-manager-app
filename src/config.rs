use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub from: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub upload_dir: PathBuf,
    /// Adds the Secure flag to the session cookie.
    pub production: bool,
    pub smtp: Option<SmtpConfig>,
    /// Max login attempts per burst (per IP).
    pub login_burst: u32,
    /// Secret code required to create the first admin (SETUP_TOKEN). In production, setup stays
    /// disabled until it is set, so nobody can claim an empty instance.
    pub setup_token: Option<String>,
}

fn env_opt(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> Self {
        let smtp = env_opt("SMTP_HOST").map(|host| SmtpConfig {
            host,
            port: env_opt("SMTP_PORT")
                .and_then(|p| p.parse().ok())
                .unwrap_or(587),
            username: env_opt("SMTP_USERNAME"),
            password: env_opt("SMTP_PASSWORD"),
            from: env_opt("SMTP_FROM").unwrap_or_else(|| "od-manager@localhost".into()),
        });
        // Vercel has a read-only filesystem except /tmp (temporary, wiped on cold starts).
        let on_vercel = env_opt("VERCEL").is_some();
        Config {
            database_url: env_opt("DATABASE_URL").unwrap_or_else(|| {
                if on_vercel {
                    "sqlite:///tmp/od.db".into()
                } else {
                    "sqlite://./data/od.db".into()
                }
            }),
            // Hosts such as Render provide PORT and expect the app to listen on all interfaces.
            bind_addr: env_opt("BIND_ADDR")
                .or_else(|| env_opt("PORT").map(|p| format!("0.0.0.0:{p}")))
                .unwrap_or_else(|| "127.0.0.1:3000".into()),
            upload_dir: env_opt("UPLOAD_DIR")
                .unwrap_or_else(|| if on_vercel { "/tmp/uploads".into() } else { "./uploads".into() })
                .into(),
            production: env_opt("PRODUCTION")
                .map(|v| v == "true" || v == "1")
                .unwrap_or(on_vercel),
            smtp,
            login_burst: 5,
            setup_token: env_opt("SETUP_TOKEN"),
        }
    }

    pub fn for_test(db_file: &std::path::Path, upload_dir: PathBuf) -> Self {
        Config {
            database_url: format!("sqlite://{}", db_file.display()),
            bind_addr: "127.0.0.1:0".into(),
            upload_dir,
            production: false,
            smtp: None,
            login_burst: 5,
            setup_token: None,
        }
    }
}
