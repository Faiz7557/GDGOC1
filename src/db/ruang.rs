use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub struct Baris {
    pub id: Uuid,
    pub mode: String,
    pub hari_simulasi: Option<NaiveDate>,
    pub kedaluwarsa: DateTime<Utc>,
    pub hidup: bool,
}

pub async fn cari(db: &PgPool, sidik: &[u8]) -> sqlx::Result<Option<Baris>> {
    sqlx::query_as(
        "SELECT id, mode, hari_simulasi, kedaluwarsa, kedaluwarsa >= now() AS hidup
         FROM ruang WHERE sidik_token = $1",
    )
    .bind(sidik)
    .fetch_optional(db)
    .await
}

pub async fn buat(db: &PgPool, sidik: &[u8]) -> sqlx::Result<Baris> {
    bersihkan(db).await?;
    sqlx::query_as(
        "INSERT INTO ruang (sidik_token) VALUES ($1)
         RETURNING id, mode, hari_simulasi, kedaluwarsa, true AS hidup",
    )
    .bind(sidik)
    .fetch_one(db)
    .await
}

pub async fn hapus(db: &PgPool, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM ruang WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn bersihkan(db: &PgPool) -> sqlx::Result<u64> {
    let hasil = sqlx::query("DELETE FROM ruang WHERE kedaluwarsa < now()")
        .execute(db)
        .await?;
    Ok(hasil.rows_affected())
}
