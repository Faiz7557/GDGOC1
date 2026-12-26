//! Biaya dipesan sebelum memanggil, lalu diganti biaya sebenarnya (AI Engineering bagian 9).

use super::{
    GalatOtak, Keluaran, Masukan, Otak, Pakai,
    luna::{self, Tagih},
};
use sqlx::PgPool;
use std::time::Instant;
use uuid::Uuid;

/// US$0,10 per ruang, dalam nanodolar.
const BATAS_RUANG: i64 = 100_000_000;
// R32: gambar ditagih per petak. Detail "high" paling banyak 2.500 petak x 1,2 menurut
// dokumentasi OpenAI untuk gpt-6-astra dan gpt-5.6-luna; belum terverifikasi untuk gpt-6-luna.
const TOKEN_GAMBAR: i64 = 3_000;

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
        Otak::Luna(l) => l.model.as_str(),
        #[cfg(debug_assertions)]
        Otak::Rekaman(_) => luna::MODEL,
    };
    let badan = luna::badan(model, m);
    let gambar = m
        .item
        .iter()
        .flat_map(|i| i["content"].as_array().into_iter().flatten())
        .filter(|c| c["type"] == "input_image")
        .count() as i64;
    let byte = (badan.to_string().len() - luna::byte_gambar(&badan)) as i64;
    let besar =
        ((byte + 2) / 3 + gambar * TOKEN_GAMBAR) * 125 + i64::from(m.tujuan.maks_keluaran()) * 500;
    let mut percobaan = 1;
    loop {
        if let Some((db, ruang)) = buku {
            pesan(db, ruang, besar).await?;
        }
        let mulai = Instant::now();
        let coba = match otak {
            Otak::Mati => return Err(GalatOtak::Mati),
            Otak::Luna(l) => l.sekali(&badan).await,
            #[cfg(debug_assertions)]
            Otak::Rekaman(r) => {
                let hasil = r.balas(m);
                let tagih = hasil
                    .as_ref()
                    .map_or(Tagih::Tidak, |k| Tagih::Pakai(k.pakai));
                luna::Coba {
                    hasil,
                    tagih,
                    ulang: None,
                }
            }
        };
        if let Some((db, ruang)) = buku {
            let (pakai, biaya) = match coba.tagih {
                Tagih::Tidak => (None, 0),
                Tagih::Pesanan => (Some(Pakai::default()), besar),
                Tagih::Pakai(p) => (Some(p), p.biaya()),
            };
            let lama = i32::try_from(mulai.elapsed().as_millis()).unwrap_or(i32::MAX);
            let catatan = pakai.map(|p| (m.tujuan.nama(), model, p, lama));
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
        match coba.ulang {
            Some(jeda) if percobaan == 1 => tokio::time::sleep(jeda).await,
            _ => return coba.hasil,
        }
        percobaan += 1;
    }
}

// Pesanan ruang langsung masuk `ai_nusd`; baris ruang dikunci lebih dulu daripada anggaran
// supaya antrean di satu ruang tidak menahan anggaran bersama.
async fn pesan(db: &PgPool, ruang: Uuid, besar: i64) -> Result<(), GalatOtak> {
    let coba = async {
        let mut tx = db.begin().await?;
        let muat_ruang = sqlx::query(
            "UPDATE ruang SET ai_nusd = ai_nusd + $1 WHERE id = $2 AND ai_nusd + $1 <= $3",
        )
        .bind(besar)
        .bind(ruang)
        .bind(BATAS_RUANG)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        let muat = muat_ruang
            && sqlx::query(
                "UPDATE anggaran_ai SET dipesan = dipesan + $1, dipesan_terakhir = now()
                 WHERE terpakai + dipesan + $1 <= batas",
            )
            .bind(besar)
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1;
        if muat {
            tx.commit().await?;
        }
        Ok::<_, sqlx::Error>(muat)
    };
    match coba.await {
        Ok(true) => Ok(()),
        Ok(false) => Err(GalatOtak::AnggaranHabis),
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
    catatan: Option<(&str, &str, Pakai, i32)>,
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
    if let Some((tujuan, model, p, lama)) = catatan {
        let token = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
        // Subkueri: ruang bisa sudah dihapus saat panggilan berjalan.
        sqlx::query(
            "INSERT INTO pemakaian_ai
               (ruang_id, tujuan, model, token_masuk, token_cache, token_keluar, biaya, milidetik)
             VALUES ((SELECT id FROM ruang WHERE id = $1), $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(ruang)
        .bind(tujuan)
        .bind(model)
        .bind(token(p.masuk))
        .bind(token(p.cache))
        .bind(token(p.keluar))
        .bind(biaya)
        .bind(lama)
        .execute(&mut *tx)
        .await?;
    }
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
