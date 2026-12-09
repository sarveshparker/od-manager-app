use std::net::SocketAddr;

use od_manager::{app, config::Config};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,od_manager=debug".into()),
        )
        .init();
    let config = Config::from_env();
    let addr = config.bind_addr.clone();
    let state = app::build_state(config).await.map_err(|e| e.to_string())?;
    let router = app::build_router(state).await.map_err(|e| e.to_string())?;

    // On Vercel the app talks to the platform through its function bridge instead of a TCP port.
    if std::env::var_os("VERCEL").is_some() {
        let service = tower::ServiceBuilder::new()
            .layer(vercel_runtime::axum::VercelLayer::new())
            .service(router);
        vercel_runtime::run(service).await?;
        return Ok(());
    }

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("OD Manager listening on http://{addr}");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
