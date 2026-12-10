use sqlx::PgPool;

/// Stores an uploaded proof file under its random name.
pub async fn put(pool: &PgPool, name: &str, data: &[u8]) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO documents (name, data) VALUES ($1, $2)")
        .bind(name)
        .bind(data)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get(pool: &PgPool, name: &str) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar("SELECT data FROM documents WHERE name = $1")
        .bind(name)
        .fetch_optional(pool)
        .await
}

pub async fn delete(pool: &PgPool, name: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM documents WHERE name = $1")
        .bind(name)
        .execute(pool)
        .await?;
    Ok(())
}
