use std::net::SocketAddr;

use od_manager::{app, config::Config};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,od_manager=debug".into()),
        )
        .init();
    let config = Config::from_env();
    let addr = config.bind_addr.clone();
    let state = app::build_state(config).await?;
    let router = app::build_router(state).await?;
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("OD Manager listening on http://{addr}");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
