use od_manager::{config::Config, db, seed};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let config = Config::from_env();
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    if seed::run(&pool).await? {
        println!("Seed data created. See README for the test accounts.");
    } else {
        println!("Seed data already present; nothing to do.");
    }
    Ok(())
}
