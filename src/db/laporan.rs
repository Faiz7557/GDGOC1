use crate::{
    galat::Galat,
    laporan::{BarisSelisih, Laporan, Penghasilan, Peringatan, urai},
};
use chrono::NaiveDate;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use tokio::sync::Semaphore;
use uuid::Uuid;

const MAKS_PESANAN: usize = 2000;
const MAKS_BARIS_BERKAS: usize = 40_000;
const MAKS_BARIS_RUANG: i64 = 100_000;
const MAKS_LAPORAN: i64 = 20;
const MAKS_PERINGATAN: usize = 200;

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
/// toko contoh tidak saling menyela. Mengembalikan mode dan hari ini ruang, dibaca di bawah kunci.
pub async fn kunci(tx: &mut PgConnection, ruang_id: Uuid) -> Result<(String, NaiveDate), Galat> {
    // Hari ini dari jam database, sama dengan stempel waktu lain: jam server aplikasi yang mundur
    // tidak boleh menggeser tenggat.
    let (mode, hari): (String, NaiveDate) = sqlx::query_as(
        "SELECT mode, COALESCE(hari_simulasi, (now() AT TIME ZONE 'Asia/Jakarta')::date)
         FROM ruang WHERE id = $1 FOR UPDATE",
    )
    .bind(ruang_id)
    .fetch_optional(tx)
    .await?
    .ok_or(Galat::TidakAda)?;
    Ok((mode, hari))
}

pub struct Berkas {
    laporan: Laporan,
    sidik: [u8; 32],
}

/// Dipisah dari `simpan` supaya penguraian tidak menahan koneksi dan kunci ruang.
pub async fn baca(isi: &[u8]) -> Result<Berkas, Galat> {
    // Izin ikut pindah ke utas pengurai: ia tidak berhenti walau permintaannya dibatalkan.
    static ANTRE: Semaphore = Semaphore::const_new(2);
    let izin = ANTRE.acquire().await.map_err(|_| Galat::Gangguan)?;
    let salinan = isi.to_vec();
    // Mengurai itu kerja CPU; jangan menahan utas runtime.
    let laporan = tokio::task::spawn_blocking(move || {
        let _izin = izin;
        urai(&salinan)
    })
    .await
    .map_err(|e| {
        eprintln!("pengurai: {e}");
        Galat::Gangguan
    })??;
    Ok(Berkas {
        laporan,
        sidik: Sha256::digest(isi).into(),
    })
}

/// Membuang komponen kelompok yang isinya berbeda dengan yang sudah tersimpan, dan
/// mengembalikan nomor pesanannya. Angka lama dan baru tidak boleh tercampur.
async fn bertentangan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    data: &mut Penghasilan,
) -> Result<BTreeSet<String>, Galat> {
    let nomor: Vec<&str> = (data.pesanan.iter().map(|b| b.nomor.as_str()))
        .chain(data.selisih.iter().map(|s| s.nomor.as_str()))
        .collect();
    let lama: Vec<(String, Option<NaiveDate>, String, String, i64)> = sqlx::query_as(
        "SELECT p.nomor, k.dilepas_pada, k.no_pengajuan, k.nama, k.jumlah
         FROM komponen k JOIN pesanan p ON p.ruang_id = $1 AND p.id = k.pesanan_id
         WHERE k.ruang_id = $1 AND p.nomor = ANY($2)",
    )
    .bind(ruang_id)
    .bind(&nomor)
    .fetch_all(&mut *tx)
    .await?;
    let selisih: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT p.nomor, s.estimasi, s.aktual
         FROM selisih_ongkir s JOIN pesanan p ON p.ruang_id = $1 AND p.id = s.pesanan_id
         WHERE s.ruang_id = $1 AND p.nomor = ANY($2)",
    )
    .bind(ruang_id)
    .bind(&nomor)
    .fetch_all(tx)
    .await?;

    let mut kelompok: HashMap<_, BTreeMap<String, i64>> = HashMap::new();
    // (pesanan, tanggal) yang sudah ada, dengan atau tanpa No. Pengajuan.
    let mut berpengajuan = HashSet::new();
    for (nomor, dilepas, pengajuan, nama, jumlah) in lama {
        berpengajuan.insert((nomor.clone(), dilepas, !pengajuan.is_empty()));
        let isi = kelompok.entry((nomor, dilepas, pengajuan)).or_default();
        isi.insert(nama, jumlah);
    }
    let mut hasil = BTreeSet::new();
    for b in &mut data.pesanan {
        let kunci = (b.nomor.clone(), b.dilepas, b.no_pengajuan.clone());
        let baru = b.komponen.iter().filter(|k| k.1.0 != 0);
        let baru: BTreeMap<String, i64> = baru.map(|k| (k.0.clone(), k.1.0)).collect();
        // Bila hanya satu pihak punya No. Pengajuan, keduanya bisa potongan yang sama.
        let beda = match kelompok.get(&kunci) {
            Some(lama) => *lama != baru,
            None => berpengajuan.contains(&(b.nomor.clone(), b.dilepas, b.no_pengajuan.is_empty())),
        };
        if beda {
            hasil.insert(b.nomor.clone());
            b.komponen.clear();
        }
    }
    for (nomor, estimasi, aktual) in selisih {
        let beda = |s: &BarisSelisih| (s.estimasi.0, s.aktual.0) != (estimasi, aktual);
        if data.selisih.iter().any(|s| s.nomor == nomor && beda(s)) {
            hasil.insert(nomor);
        }
    }
    Ok(hasil)
}

pub async fn simpan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    nama: &str,
    berkas: Berkas,
) -> Result<Ringkasan, Galat> {
    let Berkas { laporan, sidik } = berkas;
    let mut pesanan: BTreeMap<String, Pesanan> = BTreeMap::new();
    let (jenis, dari, sampai, data, mut peringatan, jumlah_pesanan) = match laporan {
        Laporan::Penghasilan(mut p) => {
            for b in &p.pesanan {
                let x = pesanan.entry(b.nomor.clone()).or_default();
                x.dibuat = x.dibuat.or(b.dibuat);
                x.cocok &= b.total_cocok;
            }
            // Sebelum nomor dari sheet lain ditambahkan: itu bukan pesanan laporan ini.
            let jumlah = pesanan.len();
            let lain = p.selisih.iter().map(|s| &s.nomor);
            for n in lain.chain(
                p.penyesuaian
                    .iter()
                    .filter_map(|a| a.nomor_pesanan.as_ref()),
            ) {
                pesanan.entry(n.clone()).or_default();
            }
            let peringatan = std::mem::take(&mut p.peringatan);
            ("penghasilan", p.dari, p.sampai, Some(p), peringatan, jumlah)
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
            ("pesanan", None, None, None, peringatan, pesanan.len())
        }
    };
    // Pengurai hanya menghitung baris penghasilan, bukan nomor dari sheet lain.
    if pesanan.len() > MAKS_PESANAN {
        return Err(Galat::BerkasTerlaluBesar);
    }
    // Dihitung sebelum yang bertentangan dibuang, supaya ikut masuk `dilewati`.
    let jumlah_komponen = |d: &Penghasilan| {
        let semua = d.pesanan.iter().flat_map(|b| &b.komponen);
        semua.filter(|k| k.1.0 != 0).count()
    };
    let mut data = data;
    let mut total_komponen = 0;
    if let Some(d) = &mut data {
        total_komponen = jumlah_komponen(d);
        if total_komponen + d.penyesuaian.len() + d.selisih.len() > MAKS_BARIS_BERKAS {
            return Err(Galat::BerkasTerlaluBesar);
        }
        let beda = bertentangan(tx, ruang_id, d).await?;
        for n in &beda {
            pesanan.entry(n.clone()).or_default().cocok = false;
        }
        let pesan = |n: &String| Peringatan {
            kode: "angka_bertentangan",
            pesan: format!(
                "Angka pesanan {n} berbeda dengan laporan yang sudah masuk; angka lama dipakai. \
                 Periksa di Seller Centre."
            ),
            sheet: None,
            baris: None,
        };
        peringatan.extend(beda.iter().take(MAKS_PERINGATAN).map(pesan));
        if beda.len() > MAKS_PERINGATAN {
            peringatan.push(Peringatan {
                kode: "peringatan_dipotong",
                pesan: format!(
                    "{} pesanan lain juga berbeda.",
                    beda.len() - MAKS_PERINGATAN
                ),
                sheet: None,
                baris: None,
            });
        }
    }

    let nama: String = nama.chars().filter(|c| !c.is_control()).take(200).collect();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO laporan (ruang_id, jenis, nama, sidik, dari, sampai, peringatan, jumlah_pesanan)
         VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb, $8)
         ON CONFLICT (ruang_id, sidik) DO NOTHING RETURNING id",
    )
    .bind(ruang_id)
    .bind(jenis)
    .bind(nama)
    .bind(&sidik[..])
    .bind(dari)
    .bind(sampai)
    .bind(Value::from_iter(peringatan.iter().map(Value::from)).to_string())
    .bind(jumlah_pesanan as i32)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Galat::LaporanGanda)?;
    // Sesudah cek ganda, supaya berkas yang sudah masuk tetap dijawab begitu.
    let laporan: i64 = sqlx::query_scalar("SELECT count(*) FROM laporan WHERE ruang_id = $1")
        .bind(ruang_id)
        .fetch_one(&mut *tx)
        .await?;
    if laporan > MAKS_LAPORAN {
        return Err(Galat::RuangPenuh(
            "Ruang ini sudah berisi 20 laporan. Hapus laporan lama di halaman Data, lalu unggah lagi.",
        ));
    }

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
        pesanan: jumlah_pesanan,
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
    hasil.dilewati += total_komponen as u64 - hasil.komponen;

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

    let baris: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM komponen WHERE ruang_id = $1)
              + (SELECT count(*) FROM penyesuaian WHERE ruang_id = $1)
              + (SELECT count(*) FROM selisih_ongkir WHERE ruang_id = $1)",
    )
    .bind(ruang_id)
    .fetch_one(&mut *tx)
    .await?;
    if baris > MAKS_BARIS_RUANG {
        return Err(Galat::RuangPenuh(
            "Data di ruang ini sudah penuh. Hapus laporan lama di halaman Data, lalu unggah lagi.",
        ));
    }
    sqlx::query("UPDATE laporan SET dilewati = $3 WHERE ruang_id = $1 AND id = $2")
        .bind(ruang_id)
        .bind(id)
        .bind(hasil.dilewati as i32)
        .execute(tx)
        .await?;

    Ok(hasil)
}

/// Mengembalikan nama laporan lain yang periodenya tumpang tindih atau tidak diketahui (R16).
pub async fn hapus(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<Vec<String>, Galat> {
    // R22: bukti surat yang sudah disetujui atau dikirim tidak boleh ikut terhapus berantai.
    let terpakai: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM bukti b
           JOIN kasus k ON k.ruang_id = $1 AND k.id = b.kasus_id
           LEFT JOIN komponen c ON c.ruang_id = $1 AND c.id = b.komponen_id
           LEFT JOIN penyesuaian p ON p.ruang_id = $1 AND p.id = b.penyesuaian_id
           LEFT JOIN selisih_ongkir s ON s.ruang_id = $1 AND s.id = b.selisih_id
           WHERE b.ruang_id = $1 AND $2 IN (c.laporan_id, p.laporan_id, s.laporan_id)
             AND (k.status IN ('disetujui','terkirim','tanpa_jawaban','dijanjikan',
                    'ditolak_platform','kembali')
                  OR k.butuh = 'bukti_platform'
                  OR EXISTS (SELECT 1 FROM surat t JOIN kiriman x
                       ON x.ruang_id = $1 AND x.surat_id = t.id
                     WHERE t.ruang_id = $1 AND t.kasus_id = k.id)))",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if terpakai {
        return Err(Galat::LaporanTerpakai);
    }
    let (jenis, dari, sampai): (String, Option<NaiveDate>, Option<NaiveDate>) = sqlx::query_as(
        "DELETE FROM laporan WHERE ruang_id = $1 AND id = $2 RETURNING jenis, dari, sampai",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Galat::TidakAda)?;
    for bersihkan in [
        // Status hanya datang dari ekspor pesanan.
        "UPDATE pesanan SET status = NULL WHERE ruang_id = $1
         AND NOT EXISTS (SELECT 1 FROM laporan WHERE ruang_id = $1 AND jenis = 'pesanan')",
        "DELETE FROM pesanan p WHERE p.ruang_id = $1 AND p.status IS NULL
         AND NOT EXISTS (SELECT 1 FROM komponen WHERE ruang_id = $1 AND pesanan_id = p.id)
         AND NOT EXISTS (SELECT 1 FROM selisih_ongkir WHERE ruang_id = $1 AND pesanan_id = p.id)
         AND NOT EXISTS (SELECT 1 FROM penyesuaian WHERE ruang_id = $1 AND nomor_pesanan = p.nomor)
         AND NOT EXISTS (SELECT 1 FROM kasus WHERE ruang_id = $1 AND pesanan_id = p.id)",
        // Pesanan tanpa komponen dan tanpa selisih tidak punya angka lagi yang bisa tidak cocok.
        "UPDATE pesanan p SET total_cocok = true WHERE p.ruang_id = $1 AND NOT p.total_cocok
         AND NOT EXISTS (SELECT 1 FROM komponen WHERE ruang_id = $1 AND pesanan_id = p.id)
         AND NOT EXISTS (SELECT 1 FROM selisih_ongkir WHERE ruang_id = $1 AND pesanan_id = p.id)",
    ] {
        sqlx::query(bersihkan)
            .bind(ruang_id)
            .execute(&mut *tx)
            .await?;
    }
    if jenis != "penghasilan" {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_scalar(
        "SELECT nama FROM laporan WHERE ruang_id = $1 AND jenis = 'penghasilan'
         AND ($2::date IS NULL OR dari IS NULL OR sampai IS NULL
              OR (dari <= $3 AND sampai >= $2))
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
           SELECT id, jenis, nama, dari, sampai, peringatan, dibuat,
             jumlah_pesanan AS pesanan, dilewati
           FROM laporan WHERE ruang_id = $1) x",
    )
    .bind(ruang_id)
    .fetch_one(&mut *tx)
    .await?;
    let pesan: String = sqlx::query_scalar(
        "SELECT coalesce(json_agg(x ORDER BY x.tanggal, x.dibuat), '[]')::text FROM (
           SELECT id, asal, teks, tanggal, dibenarkan, dibuat,
             dibaca_pada IS NOT NULL AS dibaca,
             (SELECT coalesce(json_agg(json_build_object('id', k.id,
                  'nomor_pesanan', k.nomor_pesanan, 'jenis', k.jenis, 'nominal', k.nominal,
                  'janji_sampai', k.janji_sampai, 'kutipan', k.kutipan,
                  'dibaca_oleh', k.dibaca_oleh) ORDER BY k.nomor_pesanan), '[]')
                FROM keputusan k WHERE k.ruang_id = $1 AND k.dokumen_id = d.id AND k.aktif
             ) AS keputusan,
             EXISTS (SELECT 1 FROM keputusan k WHERE k.ruang_id = $1 AND k.dokumen_id = d.id
               AND k.aktif AND k.nomor_pesanan = '?') AS tanpa_nomor
           FROM dokumen d WHERE ruang_id = $1) x",
    )
    .bind(ruang_id)
    .fetch_one(tx)
    .await?;
    let baca = |t: String| {
        serde_json::from_str::<Value>(&t).map_err(|e| {
            eprintln!("json: {e}");
            Galat::Gangguan
        })
    };
    Ok(json!({ "laporan": baca(laporan)?, "pesan": baca(pesan)? }))
}
