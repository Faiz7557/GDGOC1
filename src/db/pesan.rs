//! Pesan platform (`dokumen`) dan keputusan yang dibaca darinya.

use crate::{db::kasus::arti_dari, galat::Galat};
use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

const MAKS_PESAN: i64 = 200;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Keputusan {
    pub id: Uuid,
    pub dokumen_id: Uuid,
    pub nomor_pesanan: String,
    pub jenis: String,
    pub tanggal: NaiveDate,
    pub nominal: Option<i64>,
    pub janji_sampai: Option<NaiveDate>,
    pub kutipan: String,
    pub dibaca_oleh: String,
    pub aktif: bool,
}

pub async fn periksa_jatah(tx: &mut PgConnection, ruang_id: Uuid) -> Result<(), Galat> {
    let jumlah: i64 = sqlx::query_scalar("SELECT count(*) FROM dokumen WHERE ruang_id = $1")
        .bind(ruang_id)
        .fetch_one(tx)
        .await?;
    if jumlah >= MAKS_PESAN {
        return Err(Galat::RuangPenuh(
            "Sudah ada 200 pesan di ruang ini. Hapus data untuk mulai lagi.",
        ));
    }
    Ok(())
}

/// Pemanggil sudah memegang kunci ruang, jadi jatahnya tidak bisa terlampaui.
pub async fn tambah(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    asal: &str,
    teks: &str,
    tanggal: NaiveDate,
    dibenarkan: bool,
) -> Result<Uuid, Galat> {
    periksa_jatah(tx, ruang_id).await?;
    // Ruang berisi data penjual tidak boleh ditimpa toko contoh (R15).
    sqlx::query("UPDATE ruang SET mode = 'sendiri' WHERE id = $1 AND mode = 'kosong'")
        .bind(ruang_id)
        .execute(&mut *tx)
        .await?;
    Ok(sqlx::query_scalar(
        "INSERT INTO dokumen (ruang_id, asal, teks, tanggal, dibenarkan)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(ruang_id)
    .bind(asal)
    .bind(teks)
    .bind(tanggal)
    .bind(dibenarkan)
    .fetch_one(tx)
    .await?)
}

/// Teks hasil baca gambar menjadi bukti hanya setelah dibenarkan, dan sekali saja.
pub async fn benarkan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    teks: &str,
) -> Result<(), Galat> {
    let sudah: bool =
        sqlx::query_scalar("SELECT dibenarkan FROM dokumen WHERE ruang_id = $1 AND id = $2")
            .bind(ruang_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Galat::TidakAda)?;
    if sudah {
        return Err(Galat::StatusTidakSah);
    }
    sqlx::query("UPDATE dokumen SET teks = $3, dibenarkan = true WHERE ruang_id = $1 AND id = $2")
        .bind(ruang_id)
        .bind(id)
        .bind(teks)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn belum_dibaca(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<bool, Galat> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM dokumen
         WHERE ruang_id = $1 AND id = $2 AND dibaca_pada IS NULL)",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_one(tx)
    .await?)
}

pub async fn dari_dokumen(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    dokumen_id: Uuid,
) -> Result<Vec<Keputusan>, Galat> {
    Ok(sqlx::query_as(
        "SELECT id, dokumen_id, nomor_pesanan, jenis, tanggal, nominal, janji_sampai, kutipan,
           dibaca_oleh, aktif
         FROM keputusan WHERE ruang_id = $1 AND dokumen_id = $2 AND aktif ORDER BY nomor_pesanan",
    )
    .bind(ruang_id)
    .bind(dokumen_id)
    .fetch_all(tx)
    .await?)
}

/// Baris lama dimatikan, baris baru milik penjual.
pub async fn koreksi(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    jenis: &str,
    nominal: Option<i64>,
    nomor: Option<&str>,
) -> Result<(), Galat> {
    use crate::aturan::JenisKeputusan::*;
    let arti = arti_dari(jenis).ok_or(Galat::MasukanSalah)?;
    let lama: Keputusan = sqlx::query_as(
        "SELECT id, dokumen_id, nomor_pesanan, jenis, tanggal, nominal, janji_sampai, kutipan,
           dibaca_oleh, aktif
         FROM keputusan WHERE ruang_id = $1 AND id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Galat::TidakAda)?;
    if !lama.aktif {
        return Err(Galat::StatusTidakSah);
    }
    if let Some(n) = nomor {
        let ada: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pesanan WHERE ruang_id = $1 AND nomor = $2)",
        )
        .bind(ruang_id)
        .bind(n)
        .fetch_one(&mut *tx)
        .await?;
        if !ada {
            return Err(Galat::MasukanSalah);
        }
    }
    let nomor = nomor.unwrap_or(&lama.nomor_pesanan);
    // Putusan tanpa nomor tidak bisa menempel ke pesanan mana pun.
    if nomor == "?" && !matches!(arti, BukanKeputusan | TidakJelas) {
        return Err(Galat::MasukanSalah);
    }
    let diputus = !matches!(arti, BukanKeputusan | TidakJelas | MintaBukti);
    let setuju = matches!(arti, BandingDisetujui | KlaimDisetujui | KeberatanDisetujui);
    sqlx::query(
        "UPDATE keputusan SET aktif = false
         WHERE ruang_id = $1 AND dokumen_id = $2 AND aktif AND (id = $3 OR nomor_pesanan = $4)",
    )
    .bind(ruang_id)
    .bind(lama.dokumen_id)
    .bind(id)
    .bind(nomor)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO keputusan (ruang_id, dokumen_id, nomor_pesanan, jenis, tanggal, nominal,
           janji_sampai, kutipan, dibaca_oleh)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'penjual')",
    )
    .bind(ruang_id)
    .bind(lama.dokumen_id)
    .bind(nomor)
    .bind(jenis)
    .bind(lama.tanggal)
    .bind(nominal.or(lama.nominal).filter(|_| diputus))
    .bind(lama.janji_sampai.filter(|_| setuju))
    .bind(&lama.kutipan)
    .execute(tx)
    .await?;
    Ok(())
}
