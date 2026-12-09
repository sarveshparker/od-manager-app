use std::sync::Arc;

use sqlx::SqlitePool;
use tera::Tera;

use crate::config::Config;
use crate::mailer::Mailer;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub tera: Arc<Tera>,
    pub config: Arc<Config>,
    pub mailer: Arc<Mailer>,
}
