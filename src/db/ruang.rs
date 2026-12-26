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

pub async fn buat(db: &PgPool, sidik: &[u8], alamat: &[u8]) -> sqlx::Result<Baris> {
    bersihkan(db).await?;
    sqlx::query_as(
        "INSERT INTO ruang (sidik_token, sidik_alamat) VALUES ($1, $2)
         RETURNING id, mode, hari_simulasi, kedaluwarsa, true AS hidup",
    )
    .bind(sidik)
    .bind(alamat)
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

/// Mencatat unggahan. `false` bila alamat ini sudah mencapai `batas` byte dalam 24 jam.
pub async fn catat_unggahan(
    db: &PgPool,
    alamat: &[u8],
    byte: i64,
    batas: i64,
) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    // Unggahan bersamaan dari satu alamat antre di sini, supaya batasnya tidak dilompati.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext(encode($1, 'hex')))")
        .bind(alamat)
        .execute(&mut *tx)
        .await?;
    let muat = sqlx::query(
        "INSERT INTO unggahan (sidik_alamat, byte)
         SELECT $1, $2 WHERE $2 + (
           SELECT coalesce(sum(byte), 0) FROM unggahan
           WHERE sidik_alamat = $1 AND dibuat > now() - interval '24 hours') <= $3",
    )
    .bind(alamat)
    .bind(byte)
    .bind(batas)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    tx.commit().await?;
    Ok(muat)
}

pub async fn bersihkan(db: &PgPool) -> sqlx::Result<u64> {
    sqlx::query("DELETE FROM unggahan WHERE dibuat < now() - interval '24 hours'")
        .execute(db)
        .await?;
    let hasil = sqlx::query("DELETE FROM ruang WHERE kedaluwarsa < now()")
        .execute(db)
        .await?;
    Ok(hasil.rows_affected())
}
