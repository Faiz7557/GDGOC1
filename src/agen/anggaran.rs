//! Biaya dipesan sebelum memanggil, lalu diganti biaya sebenarnya (AI Engineering bagian 9).

use super::{
    GalatOtak, Keluaran, Masukan, Otak, Pakai,
    gemini::{self, Tagih},
};
use crate::db;
use sqlx::PgPool;
use std::time::Instant;
use uuid::Uuid;

/// US$0,30 per ruang, dalam nanodolar.
const BATAS_RUANG: i64 = 300_000_000;
/// R40: kuota paket gratis dipakai bersama, jadi percobaan (juga yang kena 429) dibatasi.
const BATAS_PANGGILAN_HARIAN: i64 = 60;
/// R46: percobaan AI penyelidik per jalan.
pub(super) const MAKS_SELIDIK: i64 = 12;
/// R62: per sidik alamat IP, supaya menghapus ruang tidak membuka jatah baru.
const BATAS_ALAMAT_HARIAN: i64 = 150;
// R32: Gemini 3 memakai paling banyak 1.120 token per gambar pada resolusi bawaan
// (ai.google.dev/gemini-api/docs/media-resolution).
const TOKEN_GAMBAR: i64 = 1_120;

pub async fn panggil_berbayar(
    db: &PgPool,
    ruang_id: Uuid,
    otak: &Otak,
    m: Masukan,
) -> Result<Keluaran, GalatOtak> {
    let (db, otak) = (db.clone(), otak.clone());
    // Tugas tersendiri: bila pemanggil dibatalkan (future di-drop), pesanan tetap dilunasi.
    tokio::spawn(async move { jalankan(Some((&db, ruang_id)), &otak, &m).await })
        .await
        .unwrap_or(Err(GalatOtak::Database))
}

/// Paling banyak dua percobaan, masing-masing dipesan dan dibukukan sendiri.
pub(super) async fn jalankan(
    buku: Option<(&PgPool, Uuid)>,
    otak: &Otak,
    m: &Masukan,
) -> Result<Keluaran, GalatOtak> {
    let model = match otak {
        Otak::Mati => return Err(GalatOtak::Mati),
        Otak::Gemini(g) => g.model.as_str(),
        #[cfg(debug_assertions)]
        Otak::Rekaman(_) => gemini::MODEL,
    };
    let badan = gemini::badan(m);
    let gambar = m
        .item
        .iter()
        .flat_map(|i| i["parts"].as_array().into_iter().flatten())
        .filter(|p| p.get("inlineData").is_some())
        .count() as i64;
    let byte = (badan.to_string().len() - gemini::byte_gambar(&badan)) as i64;
    let besar = ((byte + 2) / 3 + gambar * TOKEN_GAMBAR) * 300
        + i64::from(m.tujuan.maks_keluaran()) * 2_500;
    let mut percobaan = 1;
    loop {
        let nomor = match buku {
            Some((db, ruang)) => Some(pesan(db, ruang, besar, m.tujuan.nama(), model).await?),
            None => None,
        };
        let mulai = Instant::now();
        let coba = match otak {
            Otak::Mati => return Err(GalatOtak::Mati),
            Otak::Gemini(g) => g.sekali(&badan).await,
            #[cfg(debug_assertions)]
            Otak::Rekaman(r) => {
                let hasil = r.balas(m);
                let tagih = hasil
                    .as_ref()
                    .map_or(Tagih::Tidak, |k| Tagih::Pakai(k.pakai));
                gemini::Coba {
                    hasil,
                    tagih,
                    ulang: None,
                }
            }
        };
        if let (Some((db, ruang)), Some(nomor)) = (buku, nomor) {
            let (pakai, biaya) = match coba.tagih {
                Tagih::Tidak => (Pakai::default(), 0),
                Tagih::Pesanan => (Pakai::default(), besar),
                Tagih::Pakai(p) => (p, p.biaya()),
            };
            let lama = i32::try_from(mulai.elapsed().as_millis()).unwrap_or(i32::MAX);
            let catatan = (nomor, pakai, lama);
            // Panggilan sudah terjadi, jadi hasilnya tetap dipakai; pesanan yang tertinggal
            // dilepas jadwal harian.
            if let Err(e) = lunasi(db, ruang, besar, biaya, catatan).await {
                eprintln!("anggaran: {e}");
                if let Err(e) = lunasi(db, ruang, besar, biaya, catatan).await {
                    eprintln!("anggaran: {e}");
                }
            }
        }
        if let Err(e) = &coba.hasil {
            eprintln!("ai: {} percobaan {percobaan}: {e:?}", m.tujuan.nama());
        }
        // Gambar tanpa teks memang dijawab kosong (`INSTRUKSI_GAMBAR`); diulang pun sama.
        let gambar_kosong = matches!(m.tujuan, super::Tujuan::BacaGambar)
            && matches!(coba.hasil, Err(GalatOtak::Jawaban("kosong")));
        match coba.ulang {
            Some(jeda) if percobaan == 1 && !gambar_kosong => tokio::time::sleep(jeda).await,
            _ => return coba.hasil,
        }
        percobaan += 1;
    }
}

// Percobaannya dicatat saat dipesan, supaya panggilan bersamaan tidak melewati batas harian.
// Pesanan ruang langsung masuk `ai_nusd`; baris ruang dikunci lebih dulu daripada anggaran
// supaya antrean di satu ruang tidak menahan anggaran bersama.
async fn pesan(
    db: &PgPool,
    ruang: Uuid,
    besar: i64,
    tujuan: &str,
    model: &str,
) -> Result<i64, GalatOtak> {
    let coba = async {
        let mut tx = db.begin().await?;
        let baris: Option<Option<Vec<u8>>> = sqlx::query_scalar(
            "UPDATE ruang SET ai_nusd = ai_nusd + $1 WHERE id = $2 AND ai_nusd + $1 <= $3
             RETURNING sidik_alamat",
        )
        .bind(besar)
        .bind(ruang)
        .bind(BATAS_RUANG)
        .fetch_optional(&mut *tx)
        .await?;
        let muat_ruang = baris.is_some();
        let alamat = baris.flatten();
        // Sesudah UPDATE di atas, jadi baris ruang sudah terkunci saat dihitung.
        let mut muat = muat_ruang
            && (tujuan != "selidik"
                || db::jalan::percobaan_selidik(&mut tx, ruang).await? < MAKS_SELIDIK)
            && sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM pemakaian_ai
                 WHERE ruang_id = $1 AND dibuat > now() - interval '24 hours'",
            )
            .bind(ruang)
            .fetch_one(&mut *tx)
            .await?
                < BATAS_PANGGILAN_HARIAN
            && sqlx::query(
                // Hari hanya maju: jam yang mundur tidak membuka anggaran baru.
                "UPDATE anggaran_ai SET dipesan = dipesan + $1, dipesan_terakhir = now(),
                   terpakai = CASE WHEN hari < h THEN 0 ELSE terpakai END,
                   hari = GREATEST(hari, h)
                 FROM (SELECT ((now() AT TIME ZONE 'UTC') - interval '8 hours')::date AS h) k
                 WHERE CASE WHEN hari < h THEN 0 ELSE terpakai END + dipesan + $1 <= batas",
            )
            .bind(besar)
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1;
        // Sesudah baris anggaran dikunci: ruang lain dari alamat yang sama antre di situ, jadi
        // hitungannya tidak bisa dilompati panggilan bersamaan.
        if muat && alamat.is_some() {
            muat = sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM pemakaian_ai
                 WHERE sidik_alamat = $1 AND dibuat > now() - interval '24 hours'",
            )
            .bind(&alamat)
            .fetch_one(&mut *tx)
            .await?
                < BATAS_ALAMAT_HARIAN;
        }
        if !muat {
            return Ok(None);
        }
        let nomor: i64 = sqlx::query_scalar(
            "INSERT INTO pemakaian_ai
               (ruang_id, tujuan, model, token_masuk, token_cache, token_keluar, biaya, milidetik,
                sidik_alamat)
             VALUES ($1, $2, $3, 0, 0, 0, 0, 0, $4) RETURNING id",
        )
        .bind(ruang)
        .bind(tujuan)
        .bind(model)
        .bind(&alamat)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok::<_, sqlx::Error>(Some(nomor))
    };
    match coba.await {
        Ok(Some(nomor)) => Ok(nomor),
        Ok(None) => Err(GalatOtak::AnggaranHabis),
        Err(e) => {
            eprintln!("anggaran: {e}");
            Err(GalatOtak::Database)
        }
    }
}

async fn lunasi(
    db: &PgPool,
    ruang: Uuid,
    besar: i64,
    biaya: i64,
    (nomor, p, lama): (i64, Pakai, i32),
) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE ruang SET ai_nusd = GREATEST(ai_nusd - $1 + $2, 0) WHERE id = $3")
        .bind(besar)
        .bind(biaya)
        .bind(ruang)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE anggaran_ai SET dipesan = GREATEST(dipesan - $1, 0), terpakai = terpakai + $2",
    )
    .bind(besar)
    .bind(biaya)
    .execute(&mut *tx)
    .await?;
    let token = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
    sqlx::query(
        "UPDATE pemakaian_ai SET token_masuk = $2, token_cache = $3, token_keluar = $4,
           biaya = $5, milidetik = $6
         WHERE id = $1",
    )
    .bind(nomor)
    .bind(token(p.masuk))
    .bind(token(p.cache))
    .bind(token(p.keluar))
    .bind(biaya)
    .bind(lama)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Melepas pesanan milik proses yang mati. Satu panggilan paling lama 30 detik, jadi bila
/// tidak ada pesanan baru selama dua menit, tidak ada pemilik yang masih hidup.
pub async fn lepas_tertinggal(db: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE anggaran_ai SET dipesan = 0
         WHERE dipesan_terakhir < now() - interval '2 minutes'",
    )
    .execute(db)
    .await?;
    Ok(())
}
