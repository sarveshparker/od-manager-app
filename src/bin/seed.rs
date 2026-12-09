//! Optional demo data for local testing. Real accounts are created through /setup and /register.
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
    if !std::env::args().any(|a| a == "--demo") {
        println!("Database is ready at {}.", config.database_url);
        println!(
            "No accounts were created. Start the server and open /setup to create the first admin."
        );
        println!("(For throwaway demo accounts only: cargo run --bin seed -- --demo)");
        return Ok(());
    }
    if seed::run(&pool).await? {
        println!("Demo data created (see README, \"Demo data\").");
    } else {
        println!("Demo data already present; nothing to do.");
    }
    Ok(())
}
