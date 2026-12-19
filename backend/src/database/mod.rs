//! Databaselag: tilkobling, migreringer og spørringer.
//!
//! Alle spørringer bruker bundne parametre (aldri strengsammenslåing av
//! brukerinput). Dynamisk sortering velges fra en fast liste.

pub mod cafes;
pub mod prices;
pub mod runs;
pub mod submissions;

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::time::Duration;

pub async fn connect(database_url: &str) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url)
        .await?;
    Ok(pool)
}

pub async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::migrate!("../database/migrations").run(pool).await?;
    Ok(())
}

/// Escaper `%`, `_` og `\` for bruk i ILIKE-mønstre.
pub fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapes_like_patterns() {
        assert_eq!(super::escape_like("50%_off\\"), "50\\%\\_off\\\\");
    }
}
