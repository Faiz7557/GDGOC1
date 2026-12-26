//! Tabel `jalan` dan `langkah`, plus kueri milik alat agen.

use crate::{db::kasus::json, galat::Galat};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sqlx::PgConnection;
use std::collections::HashSet;
use uuid::Uuid;

pub async fn buat(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    jenis: &str,
    perintah: &str,
) -> Result<Uuid, Galat> {
    // Jalan yang tidak sedang dipegang dianggap ditinggalkan, supaya ruang tidak terkunci.
    sqlx::query(
        "UPDATE jalan SET status = 'gagal', dikunci_sampai = NULL
         WHERE ruang_id = $1 AND status = 'jalan' AND jenis <> 'kirim'
           AND (dikunci_sampai IS NULL OR dikunci_sampai < now())",
    )
    .bind(ruang_id)
    .execute(&mut *tx)
    .await?;
    // Indeks `jalan_aktif_idx`: satu jalan aktif per ruang.
    sqlx::query_scalar(
        "INSERT INTO jalan (ruang_id, jenis, perintah) VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(ruang_id)
    .bind(jenis)
    .bind(perintah)
    .fetch_optional(tx)
    .await?
    .ok_or(Galat::AgenSedangJalan)
}

/// Sedang bekerja, menunggu kuota AI, atau masih harus mengirim surat yang sudah disetujui.
pub async fn sibuk(tx: &mut PgConnection, ruang_id: Uuid) -> Result<bool, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM jalan WHERE ruang_id = $1 AND status = 'jalan'
           AND (jenis = 'kirim' OR dikunci_sampai > now() OR tunggu_sampai > now()))",
    )
    .bind(ruang_id)
    .fetch_one(tx)
    .await?)
}

/// Ambil giliran (Skema bagian 5). Waktu kuncinya sekaligus menjadi tanda pemegang.
pub async fn ambil(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
) -> Result<Option<DateTime<Utc>>, Galat> {
    Ok(sqlx::query_scalar(
        "UPDATE jalan SET dikunci_sampai = clock_timestamp() + interval '90 seconds'
         WHERE id = $1 AND ruang_id = $2 AND status = 'jalan'
           AND (dikunci_sampai IS NULL OR dikunci_sampai < now())
         RETURNING dikunci_sampai",
    )
    .bind(id)
    .bind(ruang_id)
    .fetch_optional(tx)
    .await?)
}

/// `None`: giliran sudah diambil tab lain (atau jalannya hilang); pemegang lama tidak boleh menulis.
pub async fn perpanjang(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    milik: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, Galat> {
    Ok(sqlx::query_scalar(
        "UPDATE jalan SET dikunci_sampai = clock_timestamp() + interval '90 seconds'
         WHERE id = $1 AND ruang_id = $2 AND status = 'jalan' AND dikunci_sampai = $3
         RETURNING dikunci_sampai",
    )
    .bind(id)
    .bind(ruang_id)
    .bind(milik)
    .fetch_optional(tx)
    .await?)
}

pub async fn lepas(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    milik: DateTime<Utc>,
) -> Result<(), Galat> {
    sqlx::query(
        "UPDATE jalan SET dikunci_sampai = NULL
         WHERE id = $1 AND ruang_id = $2 AND dikunci_sampai = $3",
    )
    .bind(id)
    .bind(ruang_id)
    .bind(milik)
    .execute(tx)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct Jalan {
    pub jenis: String,
    pub perintah: String,
    pub mode: String,
    pub status: String,
    pub ada_rencana: bool,
}

pub async fn satu(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<Jalan, Galat> {
    sqlx::query_as(
        "SELECT jenis, perintah, mode, status, rencana <> '[]' AS ada_rencana
         FROM jalan WHERE ruang_id = $1 AND id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(tx)
    .await?
    .ok_or(Galat::TidakAda)
}

/// (alat, galat, item) satu langkah.
pub type Lama = (Option<String>, Option<String>, String);

/// Semua langkah, berurutan.
pub async fn langkah(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    jalan_id: Uuid,
) -> Result<Vec<Lama>, Galat> {
    Ok(sqlx::query_as(
        "SELECT alat, hasil->>'galat', item::text FROM langkah
         WHERE ruang_id = $1 AND jalan_id = $2 ORDER BY nomor",
    )
    .bind(ruang_id)
    .bind(jalan_id)
    .fetch_all(tx)
    .await?)
}

/// Menyimpan langkah dan mengembalikan isinya untuk dikirim ke peramban: dari `hasil` hanya
/// teksnya, karena sisanya (galat, saran, kode) untuk AI.
pub async fn tambah_langkah(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    jalan_id: Uuid,
    alat: Option<&str>,
    judul: &str,
    hasil: &Value,
    item: &[Value],
) -> Result<Value, Galat> {
    let teks: String = sqlx::query_scalar(
        "WITH l AS (
           INSERT INTO langkah (ruang_id, jalan_id, nomor, alat, judul, hasil, item)
           SELECT $1, $2, coalesce(max(nomor), 0) + 1, $3, $4, $5::jsonb, $6::jsonb
           FROM langkah WHERE ruang_id = $1 AND jalan_id = $2
           RETURNING nomor, alat, judul, hasil)
         SELECT json_build_object('nomor', l.nomor, 'alat', l.alat, 'judul', l.judul,
           'hasil', json_build_object('teks', l.hasil->>'teks'), 'mode', j.mode,
           'rencana', j.rencana)::text
         FROM l, jalan j WHERE j.ruang_id = $1 AND j.id = $2",
    )
    .bind(ruang_id)
    .bind(jalan_id)
    .bind(alat)
    .bind(judul)
    .bind(hasil.to_string())
    .bind(Value::from(item.to_vec()).to_string())
    .fetch_one(tx)
    .await?;
    json(teks)
}

/// `jeda` terisi: hitungan tunggu kuota AI berturut-turut bertambah. `None`: mulai dari nol.
pub async fn tunggu(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    jeda: Option<u64>,
) -> Result<i16, Galat> {
    Ok(sqlx::query_scalar(
        "UPDATE jalan SET tunggu = CASE WHEN $3::int IS NULL THEN 0 ELSE tunggu + 1 END,
           tunggu_sampai = clock_timestamp() + make_interval(secs => $3::int)
         WHERE ruang_id = $1 AND id = $2 RETURNING tunggu",
    )
    .bind(ruang_id)
    .bind(id)
    .bind(jeda.map(|d| i32::try_from(d).unwrap_or(i32::MAX)))
    .fetch_one(tx)
    .await?)
}

/// Sisa jeda kuota dalam detik, bila jalan ini masih harus menunggu.
pub async fn sisa_tunggu(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
) -> Result<Option<u64>, Galat> {
    let detik: Option<i32> = sqlx::query_scalar(
        "SELECT ceil(extract(epoch FROM tunggu_sampai - clock_timestamp()))::int FROM jalan
         WHERE ruang_id = $1 AND id = $2 AND status = 'jalan'
           AND tunggu_sampai > clock_timestamp()",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(tx)
    .await?;
    Ok(detik.map(|d| u64::from(d.unsigned_abs().max(1))))
}

/// (pesan terbaca, keputusannya, yang belum jelas) sejak jalan ini dimulai.
pub async fn terbaca(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    jalan_id: Uuid,
) -> Result<(i64, i64, i64), Galat> {
    Ok(sqlx::query_as(
        "SELECT count(DISTINCT d.id), count(k.id),
           count(k.id) FILTER (WHERE k.jenis = 'tidak_jelas')
         FROM dokumen d
         JOIN jalan j ON j.ruang_id = $1 AND j.id = $2 AND d.dibaca_pada >= j.dibuat
         LEFT JOIN keputusan k ON k.ruang_id = $1 AND k.dokumen_id = d.id AND k.aktif
         WHERE d.ruang_id = $1",
    )
    .bind(ruang_id)
    .bind(jalan_id)
    .fetch_one(tx)
    .await?)
}

/// Percobaan AI penyelidik sejak jalan yang sedang aktif dimulai, termasuk 429 dan ulangan.
pub async fn percobaan_selidik(tx: &mut PgConnection, ruang_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM pemakaian_ai WHERE ruang_id = $1 AND tujuan = 'selidik'
           AND dibuat >= (SELECT max(dibuat) FROM jalan
                          WHERE ruang_id = $1 AND status = 'jalan' AND jenis <> 'kirim')",
    )
    .bind(ruang_id)
    .fetch_one(tx)
    .await
}

/// Kasus terakhir yang disusun langkah templat terbaru, bila masih ada sisanya.
pub async fn lanjutan_surat(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    jalan_id: Uuid,
) -> Result<Option<Uuid>, Galat> {
    let id: Option<Option<String>> = sqlx::query_scalar(
        "SELECT hasil->>'sampai' FROM langkah
         WHERE ruang_id = $1 AND jalan_id = $2 AND alat = 'susun_surat' AND item = '[]'
         ORDER BY nomor DESC LIMIT 1",
    )
    .bind(ruang_id)
    .bind(jalan_id)
    .fetch_optional(tx)
    .await?;
    Ok(id.flatten().and_then(|t| Uuid::parse_str(&t).ok()))
}

pub async fn sudah_lihat_petunjuk(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    jalan_id: Uuid,
) -> Result<bool, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM langkah WHERE ruang_id = $1 AND jalan_id = $2
           AND alat = 'lihat_petunjuk' AND hasil->>'galat' IS NULL)",
    )
    .bind(ruang_id)
    .bind(jalan_id)
    .fetch_one(tx)
    .await?)
}

pub async fn siap_tanpa_surat(tx: &mut PgConnection, ruang_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM kasus c WHERE c.ruang_id = $1 AND c.status = 'siap'
           AND NOT EXISTS (SELECT 1 FROM surat s WHERE s.ruang_id = $1 AND s.kasus_id = c.id))",
    )
    .bind(ruang_id)
    .fetch_one(tx)
    .await
}

/// `pertahankan`: rencana AI tetap berlaku. Selain itu urutan tetap menulis rencananya sendiri.
pub async fn mode_aturan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    pertahankan: bool,
) -> Result<(), Galat> {
    sqlx::query(
        "UPDATE jalan SET mode = 'aturan', rencana = CASE WHEN $3 THEN rencana ELSE '[]' END
         WHERE ruang_id = $1 AND id = $2 AND mode <> 'aturan'",
    )
    .bind(ruang_id)
    .bind(id)
    .bind(pertahankan)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn simpan_rencana(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    rencana: &Value,
) -> Result<(), Galat> {
    sqlx::query("UPDATE jalan SET rencana = $3::jsonb WHERE ruang_id = $1 AND id = $2")
        .bind(ruang_id)
        .bind(id)
        .bind(rencana.to_string())
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn selesaikan(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<(), Galat> {
    sqlx::query(
        "UPDATE jalan SET status = 'selesai', dikunci_sampai = NULL
         WHERE ruang_id = $1 AND id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .execute(tx)
    .await?;
    Ok(())
}

/// Tanpa item percakapan: itu hanya untuk dikirim ulang ke AI.
pub async fn lihat(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<Value, Galat> {
    let teks: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object('id', j.id, 'jenis', j.jenis, 'perintah', j.perintah,
           'mode', j.mode, 'status', j.status, 'rencana', j.rencana,
           'langkah', (SELECT coalesce(json_agg(json_build_object('nomor', nomor, 'alat', alat,
               'judul', judul, 'hasil', json_build_object('teks', hasil->>'teks'),
               'dibuat', dibuat) ORDER BY nomor), '[]')
             FROM langkah WHERE ruang_id = $1 AND jalan_id = $2))::text
         FROM jalan j WHERE j.ruang_id = $1 AND j.id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(tx)
    .await?;
    json(teks.ok_or(Galat::TidakAda)?)
}

/// Jalan aktif, atau yang terakhir; `null` bila belum pernah.
pub async fn terakhir(tx: &mut PgConnection, ruang_id: Uuid) -> Result<Value, Galat> {
    let teks: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object('id', id, 'jenis', jenis, 'mode', mode, 'status', status)::text
         FROM jalan WHERE ruang_id = $1 ORDER BY status = 'jalan' DESC, dibuat DESC LIMIT 1",
    )
    .bind(ruang_id)
    .fetch_optional(tx)
    .await?;
    teks.map_or(Ok(Value::Null), json)
}

/// Jalan terakhir yang bukan pengiriman; `null` bila belum pernah.
pub async fn periksa_terakhir(tx: &mut PgConnection, ruang_id: Uuid) -> Result<Value, Galat> {
    let teks: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object('id', id, 'status', status)::text
         FROM jalan WHERE ruang_id = $1 AND jenis <> 'kirim' ORDER BY dibuat DESC LIMIT 1",
    )
    .bind(ruang_id)
    .fetch_optional(tx)
    .await?;
    teks.map_or(Ok(Value::Null), json)
}

/// Nomor pesanan yang suratnya dikirim sebelum dokumen ini tercatat (R45), dengan tanggal kirim
/// tidak sesudah tanggal pesannya.
pub async fn sudah_dikirim(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    dokumen_id: Uuid,
) -> Result<HashSet<String>, Galat> {
    let nomor: Vec<String> = sqlx::query_scalar(
        "SELECT p.nomor FROM dokumen d
         JOIN kiriman k ON k.ruang_id = $1 AND k.dibuat < d.dibuat AND k.tanggal <= d.tanggal
         JOIN surat s ON s.ruang_id = $1 AND s.id = k.surat_id
         JOIN kasus c ON c.ruang_id = $1 AND c.id = s.kasus_id
         JOIN pesanan p ON p.ruang_id = $1 AND p.id = c.pesanan_id
         WHERE d.ruang_id = $1 AND d.id = $2",
    )
    .bind(ruang_id)
    .bind(dokumen_id)
    .fetch_all(tx)
    .await?;
    Ok(nomor.into_iter().collect())
}

pub async fn pesanan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    nomor: &str,
) -> Result<Option<Uuid>, Galat> {
    Ok(
        sqlx::query_scalar("SELECT id FROM pesanan WHERE ruang_id = $1 AND nomor = $2")
            .bind(ruang_id)
            .bind(nomor)
            .fetch_optional(tx)
            .await?,
    )
}

#[derive(sqlx::FromRow)]
pub struct Pesan {
    pub keputusan_id: Uuid,
    pub dokumen_id: Uuid,
    pub nomor_pesanan: String,
    pub jenis: String,
    pub tanggal: NaiveDate,
    pub kutipan: String,
    pub dibaca_oleh: String,
    pub aktif: bool,
    pub teks: String,
    /// Banyaknya yang cocok, sebelum dibatasi.
    pub jumlah: i64,
}

/// Keputusan aktif terbaru, disaring nomor dan/atau kata di teks pesannya.
pub async fn cari_pesan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    nomor: Option<&str>,
    kata: Option<&str>,
) -> Result<Vec<Pesan>, Galat> {
    Ok(sqlx::query_as(
        "SELECT k.id AS keputusan_id, k.dokumen_id, k.nomor_pesanan, k.jenis, k.tanggal,
           k.kutipan, k.dibaca_oleh, k.aktif, d.teks, count(*) OVER () AS jumlah
         FROM keputusan k JOIN dokumen d ON d.ruang_id = $1 AND d.id = k.dokumen_id
         WHERE k.ruang_id = $1 AND k.aktif AND ($2::text IS NULL OR k.nomor_pesanan = $2)
           AND ($3::text IS NULL OR strpos(lower(d.teks), lower($3)) > 0)
         ORDER BY k.tanggal DESC, k.dibuat DESC LIMIT 5",
    )
    .bind(ruang_id)
    .bind(nomor)
    .bind(kata)
    .fetch_all(tx)
    .await?)
}

pub async fn keputusan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
) -> Result<Option<Pesan>, Galat> {
    Ok(sqlx::query_as(
        "SELECT k.id AS keputusan_id, k.dokumen_id, k.nomor_pesanan, k.jenis, k.tanggal,
           k.kutipan, k.dibaca_oleh, k.aktif, d.teks, 1::bigint AS jumlah
         FROM keputusan k JOIN dokumen d ON d.ruang_id = $1 AND d.id = k.dokumen_id
         WHERE k.ruang_id = $1 AND k.id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(tx)
    .await?)
}

/// Ada persetujuan aktif untuk pesanan ini yang tidak lebih baru daripada `tanggal`.
pub async fn ada_persetujuan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    nomor: &str,
    tanggal: NaiveDate,
) -> Result<bool, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM keputusan
         WHERE ruang_id = $1 AND nomor_pesanan = $2 AND tanggal <= $3 AND aktif
           AND jenis IN ('banding_disetujui','klaim_disetujui','keberatan_disetujui'))",
    )
    .bind(ruang_id)
    .bind(nomor)
    .bind(tanggal)
    .fetch_one(tx)
    .await?)
}

pub async fn matikan_keputusan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
) -> Result<(), Galat> {
    sqlx::query("UPDATE keputusan SET aktif = false WHERE ruang_id = $1 AND id = $2")
        .bind(ruang_id)
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn catatan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
    catatan: &str,
) -> Result<(), Galat> {
    sqlx::query("UPDATE kasus SET catatan = $3, diubah = now() WHERE ruang_id = $1 AND id = $2")
        .bind(ruang_id)
        .bind(kasus_id)
        .bind(catatan)
        .execute(tx)
        .await?;
    Ok(())
}
