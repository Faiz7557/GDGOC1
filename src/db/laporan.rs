use crate::{
    galat::Galat,
    laporan::{Laporan, Peringatan, urai},
};
use chrono::NaiveDate;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

const MAKS_PESANAN: usize = 2000;

pub struct Ringkasan {
    pub id: Uuid,
    pub jenis: &'static str,
    pub dari: Option<NaiveDate>,
    pub sampai: Option<NaiveDate>,
    pub pesanan: usize,
    pub komponen: u64,
    pub penyesuaian: u64,
    pub selisih: u64,
    /// Baris yang sudah dimiliki laporan lain.
    pub dilewati: u64,
    pub peringatan: Vec<Peringatan>,
}

struct Pesanan {
    status: Option<String>,
    dibuat: Option<NaiveDate>,
    cocok: bool,
}

impl Default for Pesanan {
    fn default() -> Self {
        Pesanan {
            status: None,
            dibuat: None,
            cocok: true,
        }
    }
}

/// Mengantrekan semua penulisan data satu ruang, supaya dua unggahan atau dua pengisian
/// toko contoh tidak saling menyela. Mengembalikan mode ruang.
pub async fn kunci(tx: &mut PgConnection, ruang_id: Uuid) -> Result<String, Galat> {
    sqlx::query_scalar("SELECT mode FROM ruang WHERE id = $1 FOR UPDATE")
        .bind(ruang_id)
        .fetch_optional(tx)
        .await?
        .ok_or(Galat::TidakAda)
}

pub async fn simpan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    nama: &str,
    isi: &[u8],
) -> Result<Ringkasan, Galat> {
    let salinan = isi.to_vec();
    // Mengurai itu kerja CPU; jangan menahan utas runtime.
    let laporan = tokio::task::spawn_blocking(move || urai(&salinan))
        .await
        .map_err(|e| {
            eprintln!("pengurai: {e}");
            Galat::Gangguan
        })??;

    let mut pesanan: BTreeMap<String, Pesanan> = BTreeMap::new();
    let (jenis, dari, sampai, data, peringatan) = match laporan {
        Laporan::Penghasilan(mut p) => {
            for b in &p.pesanan {
                let x = pesanan.entry(b.nomor.clone()).or_default();
                x.dibuat = x.dibuat.or(b.dibuat);
                x.cocok &= b.total_cocok;
            }
            let lain = p.selisih.iter().map(|s| &s.nomor);
            for n in lain.chain(
                p.penyesuaian
                    .iter()
                    .filter_map(|a| a.nomor_pesanan.as_ref()),
            ) {
                pesanan.entry(n.clone()).or_default();
            }
            let peringatan = std::mem::take(&mut p.peringatan);
            ("penghasilan", p.dari, p.sampai, Some(p), peringatan)
        }
        Laporan::Pesanan(baris, peringatan) => {
            for b in baris {
                let x = Pesanan {
                    status: b.status,
                    dibuat: b.dibuat,
                    cocok: true,
                };
                pesanan.insert(b.nomor, x);
            }
            ("pesanan", None, None, None, peringatan)
        }
    };
    // Pengurai hanya menghitung baris penghasilan, bukan nomor dari sheet lain.
    if pesanan.len() > MAKS_PESANAN {
        return Err(Galat::BerkasTerlaluBesar);
    }

    let nama: String = nama.chars().filter(|c| !c.is_control()).take(200).collect();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO laporan (ruang_id, jenis, nama, sidik, dari, sampai, peringatan)
         VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb)
         ON CONFLICT (ruang_id, sidik) DO NOTHING RETURNING id",
    )
    .bind(ruang_id)
    .bind(jenis)
    .bind(nama)
    .bind(&Sha256::digest(isi)[..])
    .bind(dari)
    .bind(sampai)
    .bind(Value::from_iter(peringatan.iter().map(Value::from)).to_string())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Galat::LaporanGanda)?;

    // Ekspor pesanan menang atas status dan tanggal dibuat, urutan unggah bebas.
    // total_cocok yang pernah salah tetap salah: laporan lain tidak membuktikan baris itu benar.
    sqlx::query(
        "INSERT INTO pesanan (ruang_id, nomor, status, dibuat_pada, total_cocok)
         SELECT $1, * FROM UNNEST($2::text[], $3::text[], $4::date[], $5::bool[])
         ON CONFLICT (ruang_id, nomor) DO UPDATE SET
           status = COALESCE(EXCLUDED.status, pesanan.status),
           dibuat_pada = CASE WHEN $6
             THEN COALESCE(EXCLUDED.dibuat_pada, pesanan.dibuat_pada)
             ELSE COALESCE(pesanan.dibuat_pada, EXCLUDED.dibuat_pada) END,
           total_cocok = pesanan.total_cocok AND EXCLUDED.total_cocok",
    )
    .bind(ruang_id)
    .bind(pesanan.keys().cloned().collect::<Vec<_>>())
    .bind(
        pesanan
            .values()
            .map(|p| p.status.clone())
            .collect::<Vec<_>>(),
    )
    .bind(pesanan.values().map(|p| p.dibuat).collect::<Vec<_>>())
    .bind(pesanan.values().map(|p| p.cocok).collect::<Vec<_>>())
    .bind(jenis == "pesanan")
    .execute(&mut *tx)
    .await?;

    let mut hasil = Ringkasan {
        id,
        jenis,
        dari,
        sampai,
        pesanan: pesanan.len(),
        komponen: 0,
        penyesuaian: 0,
        selisih: 0,
        dilewati: 0,
        peringatan,
    };
    let Some(data) = data else {
        return Ok(hasil);
    };

    let (mut nomor, mut nama, mut jumlah, mut dilepas) = (vec![], vec![], vec![], vec![]);
    let (mut pengajuan, mut sheet, mut baris) = (vec![], vec![], vec![]);
    for b in &data.pesanan {
        // Dua baris berlawanan bisa berjumlah nol, yang ditolak database.
        for (n, j) in b.komponen.iter().filter(|k| k.1.0 != 0) {
            nomor.push(b.nomor.as_str());
            nama.push(n.as_str());
            jumlah.push(j.0);
            dilepas.push(b.dilepas);
            pengajuan.push(b.no_pengajuan.as_str());
            sheet.push(b.sheet.as_str());
            baris.push(b.baris as i32);
        }
    }
    let total = jumlah.len() as u64;
    hasil.komponen = sqlx::query(
        "INSERT INTO komponen
           (ruang_id, laporan_id, pesanan_id, nama, jumlah, dilepas_pada, no_pengajuan, sheet, baris)
         SELECT $1, $2, p.id, k.nama, k.jumlah, k.dilepas, k.pengajuan, k.sheet, k.baris
         FROM UNNEST($3::text[], $4::text[], $5::bigint[], $6::date[], $7::text[], $8::text[], $9::int[])
           AS k(nomor, nama, jumlah, dilepas, pengajuan, sheet, baris)
         JOIN pesanan p ON p.ruang_id = $1 AND p.nomor = k.nomor
         ON CONFLICT DO NOTHING",
    )
    .bind(ruang_id)
    .bind(id)
    .bind(nomor)
    .bind(nama)
    .bind(jumlah)
    .bind(dilepas)
    .bind(pengajuan)
    .bind(sheet)
    .bind(baris)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    hasil.dilewati += total - hasil.komponen;

    let mut muncul = HashMap::new();
    let urutan: Vec<i16> = data
        .penyesuaian
        .iter()
        .map(|a| {
            let kunci = (&a.nomor_pesanan, a.tanggal, &a.tipe, &a.alasan, a.jumlah.0);
            let n: &mut i16 = muncul.entry(kunci).or_default();
            *n = n.saturating_add(1);
            *n
        })
        .collect();
    let a = &data.penyesuaian;
    hasil.penyesuaian = sqlx::query(
        "INSERT INTO penyesuaian
           (ruang_id, laporan_id, nomor_pesanan, tanggal, tipe, alasan, jumlah, urutan, baris)
         SELECT $1, $2, * FROM UNNEST
           ($3::text[], $4::date[], $5::text[], $6::text[], $7::bigint[], $8::smallint[], $9::int[])
         ON CONFLICT DO NOTHING",
    )
    .bind(ruang_id)
    .bind(id)
    .bind(
        a.iter()
            .map(|a| a.nomor_pesanan.as_deref())
            .collect::<Vec<_>>(),
    )
    .bind(a.iter().map(|a| a.tanggal).collect::<Vec<_>>())
    .bind(a.iter().map(|a| a.tipe.as_str()).collect::<Vec<_>>())
    .bind(a.iter().map(|a| a.alasan.as_str()).collect::<Vec<_>>())
    .bind(a.iter().map(|a| a.jumlah.0).collect::<Vec<_>>())
    .bind(urutan)
    .bind(a.iter().map(|a| a.baris as i32).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    hasil.dilewati += a.len() as u64 - hasil.penyesuaian;

    let s = &data.selisih;
    hasil.selisih = sqlx::query(
        "INSERT INTO selisih_ongkir
           (ruang_id, laporan_id, pesanan_id, estimasi, aktual, alasan, baris)
         SELECT $1, $2, p.id, s.estimasi, s.aktual, s.alasan, s.baris
         FROM UNNEST($3::text[], $4::bigint[], $5::bigint[], $6::text[], $7::int[])
           AS s(nomor, estimasi, aktual, alasan, baris)
         JOIN pesanan p ON p.ruang_id = $1 AND p.nomor = s.nomor
         ON CONFLICT DO NOTHING",
    )
    .bind(ruang_id)
    .bind(id)
    .bind(s.iter().map(|s| s.nomor.as_str()).collect::<Vec<_>>())
    .bind(s.iter().map(|s| s.estimasi.0).collect::<Vec<_>>())
    .bind(s.iter().map(|s| s.aktual.0).collect::<Vec<_>>())
    .bind(s.iter().map(|s| s.alasan.as_str()).collect::<Vec<_>>())
    .bind(s.iter().map(|s| s.baris as i32).collect::<Vec<_>>())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    hasil.dilewati += s.len() as u64 - hasil.selisih;

    Ok(hasil)
}

/// Mengembalikan nama laporan lain yang periodenya tumpang tindih (R16).
pub async fn hapus(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<Vec<String>, Galat> {
    let (dari, sampai): (Option<NaiveDate>, Option<NaiveDate>) = sqlx::query_as(
        "DELETE FROM laporan WHERE ruang_id = $1 AND id = $2 RETURNING dari, sampai",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Galat::TidakAda)?;
    // Pesanan tanpa komponen tidak punya angka lagi yang bisa tidak cocok.
    sqlx::query(
        "UPDATE pesanan p SET total_cocok = true WHERE p.ruang_id = $1 AND NOT p.total_cocok
         AND NOT EXISTS (SELECT 1 FROM komponen k WHERE k.ruang_id = $1 AND k.pesanan_id = p.id)",
    )
    .bind(ruang_id)
    .execute(&mut *tx)
    .await?;
    Ok(sqlx::query_scalar(
        "SELECT nama FROM laporan WHERE ruang_id = $1 AND dari <= $3 AND sampai >= $2
         ORDER BY dari, nama",
    )
    .bind(ruang_id)
    .bind(dari)
    .bind(sampai)
    .fetch_all(tx)
    .await?)
}

pub async fn daftar(tx: &mut PgConnection, ruang_id: Uuid) -> Result<Value, Galat> {
    let laporan: String = sqlx::query_scalar(
        "SELECT coalesce(json_agg(x ORDER BY x.dibuat, x.nama), '[]')::text FROM (
           SELECT l.id, l.jenis, l.nama, l.dari, l.sampai, l.peringatan, l.dibuat,
             CASE l.jenis WHEN 'penghasilan' THEN
               (SELECT count(DISTINCT k.pesanan_id) FROM komponen k
                WHERE k.ruang_id = $1 AND k.laporan_id = l.id)
             END AS pesanan
           FROM laporan l WHERE l.ruang_id = $1) x",
    )
    .bind(ruang_id)
    .fetch_one(&mut *tx)
    .await?;
    let pesan: String = sqlx::query_scalar(
        "SELECT coalesce(json_agg(x ORDER BY x.tanggal, x.dibuat), '[]')::text FROM (
           SELECT id, asal, teks, tanggal, dibenarkan, dibuat
           FROM dokumen WHERE ruang_id = $1) x",
    )
    .bind(ruang_id)
    .fetch_one(tx)
    .await?;
    // json_agg selalu menghasilkan JSON yang sah.
    let baca = |t: String| serde_json::from_str::<Value>(&t).unwrap_or_default();
    Ok(json!({ "laporan": baca(laporan), "pesan": baca(pesan) }))
}
