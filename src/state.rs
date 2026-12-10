use std::sync::Arc;

use sqlx::PgPool;
use tera::Tera;

use crate::config::Config;
use crate::mailer::Mailer;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub tera: Arc<Tera>,
    pub config: Arc<Config>,
    pub mailer: Arc<Mailer>,
}
