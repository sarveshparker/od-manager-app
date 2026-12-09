//! Vercel entry point. Every request is routed here (see vercel.json) and handled by the same
//! axum router as the normal server. Vercel has no permanent disk, so the SQLite database and uploads
//! live in the function's temporary storage and are lost on cold starts: demo use only.
use od_manager::{app, config::Config};
use tower::ServiceBuilder;
use vercel_runtime::axum::VercelLayer;
use vercel_runtime::{Error, run};

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,od_manager=debug".into()),
        )
        .without_time()
        .init();
    let mut config = Config::from_env();
    config.database_url = "sqlite:///tmp/od.db".into();
    config.upload_dir = "/tmp/uploads".into();
    config.production = true;
    let state = app::build_state(config).await.map_err(|e| e.to_string())?;
    let router = app::build_router(state).await.map_err(|e| e.to_string())?;
    let service = ServiceBuilder::new()
        .layer(VercelLayer::new())
        .service(router);
    run(service).await
}
