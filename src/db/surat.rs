//! Tabel `surat`, `persetujuan`, dan `kiriman`.

use crate::{db::kasus::json, galat::Galat, uang::Rupiah};
use chrono::NaiveDate;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Debug, sqlx::FromRow)]
pub struct Surat {
    pub id: Uuid,
    pub versi: i16,
    pub jenis: String,
    pub narasi: String,
    pub isi: String,
    #[sqlx(try_from = "i64")]
    pub nominal: Rupiah,
    pub sidik: Vec<u8>,
    pub ditulis_oleh: String,
    pub terkirim: bool,
    /// Tanggal WIB versi ini disusun.
    pub disusun: NaiveDate,
}

pub async fn terakhir(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
) -> Result<Option<Surat>, Galat> {
    Ok(sqlx::query_as(
        "SELECT id, versi, jenis, narasi, isi, nominal, sidik, ditulis_oleh,
           (s.dibuat AT TIME ZONE 'Asia/Jakarta')::date AS disusun, EXISTS
           (SELECT 1 FROM kiriman k WHERE k.ruang_id = $1 AND k.surat_id = s.id) AS terkirim
         FROM surat s WHERE s.ruang_id = $1 AND s.kasus_id = $2 ORDER BY s.versi DESC LIMIT 1",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .fetch_optional(tx)
    .await?)
}

pub async fn simpan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
    s: &Surat,
) -> Result<Uuid, Galat> {
    Ok(sqlx::query_scalar(
        "INSERT INTO surat
           (ruang_id, kasus_id, versi, jenis, narasi, isi, nominal, sidik, ditulis_oleh)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .bind(s.versi)
    .bind(&s.jenis)
    .bind(&s.narasi)
    .bind(&s.isi)
    .bind(s.nominal.0)
    .bind(&s.sidik)
    .bind(&s.ditulis_oleh)
    .fetch_one(tx)
    .await?)
}

/// Satu-satunya penulis tabel `persetujuan`; dipanggil hanya oleh `surat::setujui`.
pub async fn izinkan(tx: &mut PgConnection, ruang_id: Uuid, s: &Surat) -> Result<(), Galat> {
    sqlx::query("INSERT INTO persetujuan (ruang_id, surat_id, sidik) VALUES ($1, $2, $3)")
        .bind(ruang_id)
        .bind(s.id)
        .bind(&s.sidik)
        .execute(tx)
        .await?;
    Ok(())
}

/// Surat berizin yang belum terkirim: (izin, surat).
pub async fn berizin(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
) -> Result<Option<(Uuid, Uuid)>, Galat> {
    Ok(sqlx::query_as(
        "SELECT p.id, s.id FROM surat s
         JOIN persetujuan p ON p.ruang_id = $1 AND p.surat_id = s.id AND p.sidik = s.sidik
         WHERE s.ruang_id = $1 AND s.kasus_id = $2 AND NOT EXISTS
           (SELECT 1 FROM kiriman k WHERE k.ruang_id = $1 AND k.surat_id = s.id)
         ORDER BY s.versi DESC LIMIT 1",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .fetch_optional(tx)
    .await?)
}

/// Izin yang belum dipakai dihapus, dan jalan kirim yang menunggunya ditutup.
pub async fn cabut(tx: &mut PgConnection, ruang_id: Uuid, kasus_id: Uuid) -> Result<(), Galat> {
    sqlx::query(
        "DELETE FROM persetujuan p USING surat s
         WHERE p.ruang_id = $1 AND s.ruang_id = $1 AND s.id = p.surat_id AND s.kasus_id = $2
           AND NOT EXISTS
             (SELECT 1 FROM kiriman k WHERE k.ruang_id = $1 AND k.persetujuan_id = p.id)",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE jalan SET status = 'selesai', dikunci_sampai = NULL
         WHERE ruang_id = $1 AND jenis = 'kirim' AND status = 'jalan' AND perintah = $2::text",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn kirim(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    (persetujuan_id, surat_id): (Uuid, Uuid),
    cara: &str,
    tanggal: NaiveDate,
    batas: NaiveDate,
) -> Result<(), Galat> {
    sqlx::query(
        "INSERT INTO kiriman (ruang_id, surat_id, persetujuan_id, cara, tanggal, batas_tanggapan)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(ruang_id)
    .bind(surat_id)
    .bind(persetujuan_id)
    .bind(cara)
    .bind(tanggal)
    .bind(batas)
    .execute(tx)
    .await?;
    Ok(())
}

/// Tanggal kiriman terakhir kasus ini; ada berarti surat berikutnya surat lanjutan.
pub async fn dikirim_pada(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
) -> Result<Option<NaiveDate>, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT max(k.tanggal) FROM kiriman k
         JOIN surat s ON s.ruang_id = $1 AND s.id = k.surat_id
         WHERE k.ruang_id = $1 AND s.kasus_id = $2",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .fetch_one(tx)
    .await?)
}

/// (tanggal, kejadian, teks pesan) kasus ini, urut waktu. Tanggalnya tanggal toko, bukan jam server.
pub async fn kejadian(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
) -> Result<Vec<(NaiveDate, String, Option<String>)>, Galat> {
    Ok(sqlx::query_as(
        "WITH c AS (SELECT p.nomor, p.dibuat_pada FROM kasus k
           JOIN pesanan p ON p.ruang_id = $1 AND p.id = k.pesanan_id
           WHERE k.ruang_id = $1 AND k.id = $2),
         t AS (SELECT s.jenis, k.tanggal, k.batas_tanggapan, k.dibuat FROM kiriman k
           JOIN surat s ON s.ruang_id = $1 AND s.id = k.surat_id
           WHERE k.ruang_id = $1 AND s.kasus_id = $2)
         SELECT tanggal, apa, teks FROM (
           SELECT dibuat_pada AS tanggal, 0 AS urut, 'Pesanan dibuat' AS apa, NULL AS teks FROM c
             WHERE dibuat_pada IS NOT NULL
           UNION ALL
           SELECT h.tanggal, 1, 'Pesan platform', h.kutipan FROM c
             JOIN keputusan h ON h.ruang_id = $1 AND h.nomor_pesanan = c.nomor AND h.aktif
           UNION ALL
           SELECT tanggal, 2, 'Surat ' || jenis || ' dikirim', NULL FROM t
           UNION ALL
           SELECT batas_tanggapan, 3, 'Batas tanggapan lewat tanpa jawaban', NULL FROM t
             WHERE EXISTS (SELECT 1 FROM peristiwa e WHERE e.ruang_id = $1 AND e.kasus_id = $2
               AND e.ke = 'tanpa_jawaban' AND e.dibuat > t.dibuat
               AND NOT EXISTS (SELECT 1 FROM t l WHERE l.dibuat > t.dibuat AND l.dibuat < e.dibuat))
         ) x ORDER BY tanggal, urut",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .fetch_all(tx)
    .await?)
}

/// Isi semua surat kasus ini yang sudah dikirim, urut versi.
pub async fn terkirim(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
) -> Result<Vec<String>, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT s.isi FROM surat s JOIN kiriman k ON k.ruang_id = $1 AND k.surat_id = s.id
         WHERE s.ruang_id = $1 AND s.kasus_id = $2 ORDER BY s.versi",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .fetch_all(tx)
    .await?)
}

/// Surat terbaru untuk layar kasus; `null` bila belum ada.
pub async fn lihat(tx: &mut PgConnection, ruang_id: Uuid, kasus_id: Uuid) -> Result<Value, Galat> {
    let teks: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object('id', s.id, 'versi', s.versi, 'jenis', s.jenis,
           'narasi', s.narasi, 'isi', s.isi, 'nominal', s.nominal,
           'sidik', encode(s.sidik, 'hex'), 'ditulis_oleh', s.ditulis_oleh,
           'kiriman', (SELECT json_build_object('cara', cara, 'tanggal', tanggal,
               'batas_tanggapan', batas_tanggapan)
             FROM kiriman WHERE ruang_id = $1 AND surat_id = s.id))::text
         FROM surat s WHERE s.ruang_id = $1 AND s.kasus_id = $2 ORDER BY s.versi DESC LIMIT 1",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .fetch_optional(tx)
    .await?;
    teks.map_or(Ok(Value::Null), json)
}

/// Nomor pesanan tiap kasus, untuk judul langkah dan perihal surat.
pub async fn sebutan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<String>, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(p.nomor, 'PPh 22') FROM kasus k
         LEFT JOIN pesanan p ON p.ruang_id = $1 AND p.id = k.pesanan_id
         WHERE k.ruang_id = $1 AND k.id = ANY($2) ORDER BY 1",
    )
    .bind(ruang_id)
    .bind(ids)
    .fetch_all(tx)
    .await?)
}

/// Narasi kasus ini sudah pernah ditolak di jalan ini.
pub async fn pernah_ditolak(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    jalan_id: Uuid,
    kasus_id: &str,
) -> Result<bool, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM langkah WHERE ruang_id = $1 AND jalan_id = $2
           AND alat = 'susun_surat' AND hasil->'ditolak' ? $3)",
    )
    .bind(ruang_id)
    .bind(jalan_id)
    .bind(kasus_id)
    .fetch_one(tx)
    .await?)
}
