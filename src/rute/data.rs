use crate::{
    Keadaan,
    agen::{
        GalatOtak, Masukan, Tujuan, anggaran::panggil_berbayar, baca::INSTRUKSI_GAMBAR,
        gemini::pesan_gambar,
    },
    db,
    galat::Galat,
    kasus,
    rute::{
        kasus::{MAKS_FOTO_BYTE, mime},
        ruang::{Mode, Ruang},
    },
    samar::samar,
    simulasi,
};
use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, Path, State, multipart::MultipartError, multipart::MultipartRejection},
    http::StatusCode,
};
use chrono::NaiveDate;
use serde_json::{Value, json};
use uuid::Uuid;

/// 4 MB untuk berkasnya, ditambah ruang untuk pembungkus multipart.
pub const MAKS_BADAN: usize = 4 * 1024 * 1024 + 64 * 1024;

pub(super) fn galat_unggah(e: MultipartError) -> Galat {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        Galat::BerkasTerlaluBesar
    } else {
        Galat::MasukanSalah
    }
}

pub async fn unggah(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Result<Multipart, MultipartRejection>,
) -> Result<Json<Value>, Galat> {
    let mut badan = badan.map_err(|_| Galat::MasukanSalah)?;
    let bagian = badan.next_field().await.map_err(galat_unggah)?;
    let bagian = bagian.ok_or(Galat::MasukanSalah)?;
    let nama = bagian.file_name().ok_or(Galat::MasukanSalah)?.to_string();
    let isi = bagian.bytes().await.map_err(galat_unggah)?;

    let berkas = db::laporan::baca(&isi).await?;

    let mut tx = k.db.begin().await?;
    let hari_ini = db::laporan::kunci(&mut tx, ruang.id).await?.1;
    let ruang = Ruang { hari_ini, ..ruang };
    let r = db::laporan::simpan(&mut tx, ruang.id, &nama, berkas).await?;
    db::kasus::baca_ulang_tanpa_nomor(&mut tx, ruang.id).await?;
    sqlx::query("UPDATE ruang SET mode = 'sendiri' WHERE id = $1 AND mode = 'kosong'")
        .bind(ruang.id)
        .execute(&mut *tx)
        .await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(json!({
        "id": r.id.to_string(),
        "jenis": r.jenis,
        "dari": r.dari.map(|d| d.to_string()),
        "sampai": r.sampai.map(|d| d.to_string()),
        "pesanan": r.pesanan,
        "komponen": r.komponen,
        "penyesuaian": r.penyesuaian,
        "selisih": r.selisih,
        "dilewati": r.dilewati,
        "peringatan": r.peringatan.iter().map(Value::from).collect::<Vec<_>>(),
    })))
}

pub async fn hapus(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
) -> Result<Json<Value>, Galat> {
    let id = Uuid::parse_str(&id).map_err(|_| Galat::TidakAda)?;
    let mut tx = k.db.begin().await?;
    let hari_ini = db::laporan::kunci(&mut tx, ruang.id).await?.1;
    let ruang = Ruang { hari_ini, ..ruang };
    let tumpang = db::laporan::hapus(&mut tx, ruang.id, id).await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    let peringatan: Vec<Value> = (!tumpang.is_empty())
        .then(|| {
            let pesan = format!(
                "Periodenya mungkin tumpang tindih dengan {}. Baris yang sama ikut terhapus; \
                 hapus lalu unggah ulang laporan itu.",
                tumpang.join(", ")
            );
            json!({ "kode": "periode_tumpang_tindih", "pesan": pesan })
        })
        .into_iter()
        .collect();
    Ok(Json(json!({ "dihapus": true, "peringatan": peringatan })))
}

pub async fn lihat(State(k): State<Keadaan>, ruang: Ruang) -> Result<Json<Value>, Galat> {
    let mut db = k.db.acquire().await?;
    Ok(Json(db::laporan::daftar(&mut db, ruang.id).await?))
}

pub async fn contoh(State(k): State<Keadaan>, ruang: Ruang) -> Result<Json<Value>, Galat> {
    let mut tx = k.db.begin().await?;
    // Diperiksa di bawah kunci: unggahan yang berjalan bersamaan tidak boleh ikut terhapus (R15).
    if db::laporan::kunci(&mut tx, ruang.id).await?.0 == "sendiri" {
        return Err(Galat::RuangBerisiData);
    }
    simulasi::isi_toko_contoh(&mut tx, ruang.id).await?;
    // Tanggal simulasi baru saja dipasang, jadi ruang dari ekstraktor sudah basi.
    let ruang = Ruang {
        mode: Mode::Contoh,
        hari_ini: simulasi::HARI_INI,
        ..ruang
    };
    // Mode AI: kasus lama baru saja dihapus, jadi ini tidak melakukan apa-apa (R4).
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(
        json!({ "mode": "contoh", "hari_ini": ruang.hari_ini.to_string() }),
    ))
}

const MAKS_TEKS: usize = 20_000;

/// Disamarkan sebelum disimpan, jadi sebelum dikirim ke mana pun.
fn rapikan(teks: &str) -> String {
    // Postgres menolak NUL.
    let bersih: String = teks
        .chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .collect();
    samar(bersih.trim())
}

fn teks_pesan(v: &Value) -> Result<String, Galat> {
    let mentah = v.as_str().ok_or(Galat::MasukanSalah)?;
    // Ditolak sebelum diproses, supaya kiriman raksasa tidak membuang CPU.
    if mentah.chars().count() > MAKS_TEKS {
        return Err(Galat::MasukanSalah);
    }
    let teks = rapikan(mentah);
    if teks.is_empty() || teks.chars().count() > MAKS_TEKS {
        return Err(Galat::MasukanSalah);
    }
    Ok(teks)
}

fn tanggal_pesan(teks: &str, hari_ini: NaiveDate) -> Result<NaiveDate, Galat> {
    teks.parse()
        .ok()
        .filter(|&t| t <= hari_ini)
        .ok_or(Galat::MasukanSalah)
}

/// Objek JSON yang isiannya hanya dari `boleh`.
fn objek(badan: &[u8], boleh: &[&str]) -> Result<Value, Galat> {
    let v: Value = serde_json::from_slice(badan).map_err(|_| Galat::MasukanSalah)?;
    let sah = v
        .as_object()
        .is_some_and(|o| o.keys().all(|k| boleh.contains(&k.as_str())));
    sah.then_some(v).ok_or(Galat::MasukanSalah)
}

/// Mode tanpa AI langsung membacanya; mode AI menunggu agen (R4).
pub async fn pesan(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    let v = objek(&badan, &["teks", "tanggal"])?;
    let teks = teks_pesan(&v["teks"])?;
    let mut tx = k.db.begin().await?;
    let hari_ini = db::laporan::kunci(&mut tx, ruang.id).await?.1;
    let ruang = Ruang { hari_ini, ..ruang };
    let tanggal = tanggal_pesan(v["tanggal"].as_str().unwrap_or(""), hari_ini)?;
    let id = db::pesan::tambah(&mut tx, ruang.id, "tempel", &teks, tanggal, true).await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id.to_string() })))
}

fn base64(isi: &[u8]) -> String {
    const HURUF: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut hasil = String::with_capacity(isi.len().div_ceil(3) * 4);
    for p in isi.chunks(3) {
        let n = (0..3).fold(0, |n, i| n << 8 | u32::from(*p.get(i).unwrap_or(&0)));
        for i in 0..4 {
            hasil.push(if i <= p.len() {
                char::from(HURUF[(n >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    hasil
}

/// Gambar hanya disalin teksnya lalu dibuang; teksnya belum menjadi bukti.
pub async fn gambar(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Result<Multipart, MultipartRejection>,
) -> Result<Json<Value>, Galat> {
    let mut badan = badan.map_err(|_| Galat::MasukanSalah)?;
    let (mut isi, mut tanggal) = (None, None);
    while let Some(bagian) = badan.next_field().await.map_err(galat_unggah)? {
        match bagian.name() {
            Some("berkas") => isi = Some(bagian.bytes().await.map_err(galat_unggah)?),
            Some("tanggal") => tanggal = Some(bagian.text().await.map_err(galat_unggah)?),
            _ => return Err(Galat::MasukanSalah),
        }
    }
    let isi = isi.ok_or(Galat::MasukanSalah)?;
    if isi.len() > MAKS_FOTO_BYTE {
        return Err(Galat::BerkasTerlaluBesar);
    }
    let tipe = mime(&isi).ok_or(Galat::MasukanSalah)?;
    let tanggal = match tanggal {
        Some(t) => tanggal_pesan(&t, ruang.hari_ini)?,
        None => ruang.hari_ini,
    };
    if !k.otak.aktif() {
        return Err(Galat::GambarBelumTerbaca);
    }
    // Diperiksa sebelum membayar; diperiksa lagi di bawah kunci saat menyimpan.
    db::pesan::periksa_jatah(&mut *k.db.acquire().await?, ruang.id).await?;
    let m = Masukan {
        tujuan: Tujuan::BacaGambar,
        instruksi: INSTRUKSI_GAMBAR,
        item: vec![pesan_gambar(tipe, &base64(&isi))],
        alat: &[],
        skema: None,
    };
    let balasan = panggil_berbayar(&k.db, ruang.id, &k.otak, m).await;
    let terbaca = match balasan {
        // Gambarnya mungkin baik-baik saja; kuotanya yang penuh.
        Err(GalatOtak::Penuh(_) | GalatOtak::Http(429)) => return Err(Galat::TerlaluSering),
        b => b.ok().and_then(|b| b.teks).unwrap_or_default(),
    };
    let terbaca: String = terbaca.chars().take(MAKS_TEKS).collect();
    // "[email]" bisa lebih panjang daripada alamat pendek yang digantinya.
    let teks: String = rapikan(&terbaca).chars().take(MAKS_TEKS).collect();
    if teks.is_empty() {
        return Err(Galat::GambarBelumTerbaca);
    }
    let mut tx = k.db.begin().await?;
    db::laporan::kunci(&mut tx, ruang.id).await?;
    let id = db::pesan::tambah(&mut tx, ruang.id, "gambar", &teks, tanggal, false).await?;
    tx.commit().await?;
    Ok(Json(json!({
        "id": id.to_string(), "teks": teks, "tanggal": tanggal.to_string()
    })))
}

pub async fn benarkan(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    let id = Uuid::parse_str(&id).map_err(|_| Galat::TidakAda)?;
    let teks = teks_pesan(&objek(&badan, &["teks"])?["teks"])?;
    let mut tx = k.db.begin().await?;
    let hari_ini = db::laporan::kunci(&mut tx, ruang.id).await?.1;
    let ruang = Ruang { hari_ini, ..ruang };
    db::pesan::benarkan(&mut tx, ruang.id, id, &teks).await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id.to_string(), "teks": teks })))
}

pub async fn koreksi(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    let id = Uuid::parse_str(&id).map_err(|_| Galat::TidakAda)?;
    let v = objek(&badan, &["jenis", "nominal", "nomor_pesanan"])?;
    let jenis = v["jenis"].as_str().ok_or(Galat::MasukanSalah)?;
    let nominal = match &v["nominal"] {
        Value::Null => None,
        // R11: batas satu nominal.
        n => Some(
            n.as_i64()
                .filter(|n| (1..=1_000_000_000_000).contains(n))
                .ok_or(Galat::MasukanSalah)?,
        ),
    };
    let nomor = match &v["nomor_pesanan"] {
        Value::Null => None,
        n => Some(n.as_str().ok_or(Galat::MasukanSalah)?),
    };
    let mut tx = k.db.begin().await?;
    let hari_ini = db::laporan::kunci(&mut tx, ruang.id).await?.1;
    let ruang = Ruang { hari_ini, ..ruang };
    db::pesan::koreksi(&mut tx, ruang.id, id, jenis, nominal, nomor).await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(json!({ "dikoreksi": true })))
}
