pub mod galat;
pub mod kalender;
pub mod uang;

use axum::{Json, Router, extract::State, routing::get};
use galat::Galat;
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;

#[derive(Clone)]
pub struct Keadaan {
    pub db: sqlx::PgPool,
}

pub fn aplikasi(k: Keadaan) -> Router {
    Router::new()
        .route("/api/sehat", get(sehat))
        .fallback(async || Galat::TidakAda)
        .with_state(k)
}

pub async fn keadaan_dari_env() -> Result<Keadaan, Galat> {
    let url = std::env::var("DATABASE_URL").map_err(|_| {
        eprintln!("DATABASE_URL belum diisi");
        Galat::Gangguan
    })?;
    // Cache prepared statement sqlx sengaja dibiarkan aktif: PgBouncer mode transaksi (Neon)
    // melacak statement bernama, sedangkan statement tanpa nama bisa hilang di antara dua Sync.
    let db = PgPoolOptions::new().max_connections(3).connect_lazy(&url)?;
    Ok(Keadaan { db })
}

async fn sehat(State(k): State<Keadaan>) -> Result<Json<Value>, Galat> {
    sqlx::query("SELECT 1").execute(&k.db).await?;
    Ok(Json(json!({ "database": true })))
}
