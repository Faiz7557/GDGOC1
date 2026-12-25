use crate::{
    Keadaan,
    aturan::periode_klaim,
    dasar::{self, PASAL_14},
    db,
    galat::Galat,
    kasus::{self, Pelaku, Status},
    rute::{data::galat_unggah, ruang::Ruang},
};
use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, Path, State, multipart::MultipartRejection},
    http::header,
    response::{IntoResponse, Response},
};
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

/// 1 MB untuk fotonya, ditambah ruang untuk pembungkus multipart.
pub const MAKS_BADAN_FOTO: usize = MAKS_FOTO_BYTE + 64 * 1024;
pub(super) const MAKS_FOTO_BYTE: usize = 1024 * 1024;
const MAKS_ALASAN: usize = 500;

fn uuid(teks: &str) -> Result<Uuid, Galat> {
    Uuid::parse_str(teks).map_err(|_| Galat::TidakAda)
}

fn tanggal(teks: &str) -> String {
    const BULAN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    teks.parse::<NaiveDate>().map_or_else(
        |_| teks.to_string(),
        |t| format!("{} {} {}", t.day(), BULAN[t.month0() as usize], t.year()),
    )
}

/// Teks persis App Flow 4.4.
async fn pertanyaan(tx: &mut PgConnection, ruang: &Ruang, k: &Value) -> Result<Value, Galat> {
    if k["status"] != "ditahan" {
        return Ok(Value::Null);
    }
    let nomor = k["nomor_pesanan"].as_str().unwrap_or("");
    let butuh = k["butuh"].as_str().unwrap_or("");
    let (teks, cara) = match butuh {
        "keputusan" => (
            format!("Apakah ada pesan yang menyatakan hasil banding {nomor}?"),
            "tempel_pesan",
        ),
        "arti_pesan" => ("Apa arti pesan ini?".into(), "pilih_arti"),
        "nominal" => ("Berapa rupiah yang disetujui?".into(), "isi_angka"),
        "foto_timbangan" => (
            format!(
                "Unggah foto paket di atas timbangan sebelum {}.",
                tanggal(k["tenggat"].as_str().unwrap_or(""))
            ),
            "unggah_foto",
        ),
        "laporan_agustus_september" => (
            "Unggah laporan 1 Agustus sampai 30 September 2026.".into(),
            "unggah_laporan",
        ),
        "pilihan_lewat_tenggat" => {
            let dibuat = k["dibuat_pada"].as_str().unwrap_or("").parse::<NaiveDate>();
            let lewat = dibuat.map_or(0, |d| (ruang.hari_ini - d).num_days() - 30);
            (
                format!(
                    "Batas klaim 30 hari sudah lewat {lewat} hari. Tetap ajukan keberatan tertulis?"
                ),
                "ya_tidak",
            )
        }
        "laporan_pencairan" => {
            let id = uuid(k["id"].as_str().unwrap_or(""))?;
            let id = db::kasus::satu(tx, ruang.id, id).await?.pesanan_id;
            let d = db::kasus::data_pesanan(tx, ruang.id, id.ok_or(Galat::Gangguan)?).await?;
            // Kosong bila persetujuannya sudah dikoreksi dan kasus belum disinkronkan.
            let masa = periode_klaim(&d).map_or_else(
                || "masa pencairan klaim ini".into(),
                |(dari, sampai)| {
                    format!(
                        "{} sampai {}",
                        tanggal(&dari.to_string()),
                        tanggal(&sampai.to_string())
                    )
                },
            );
            (
                format!(
                    "Laporanmu belum mencakup {masa}. Unggah laporan periode itu, atau cek \
                     Seller Centre: apakah uangnya memang belum masuk?"
                ),
                "unggah_laporan_atau_belum_masuk",
            )
        }
        // Tanpa tanggal pesanan, tenggat klaim tidak bisa dihitung.
        "cek_laporan" if k["jenis"] == "selisih_ongkir" && k["dibuat_pada"].is_null() => (
            "Unggah ekspor pesanan supaya tanggalnya diketahui.".into(),
            "unggah_laporan",
        ),
        "cek_laporan" => (
            "Jumlah komponen pesanan ini tidak sama dengan totalnya. Cek rinciannya di Seller \
             Centre, lalu pilih."
                .into(),
            "angka_benar_atau_tutup",
        ),
        _ => (
            "Platform meminta bukti tambahan:".into(),
            "unggah_foto_lalu_tandai",
        ),
    };
    let dikutip: &[&str] = match butuh {
        "arti_pesan" => &[
            "tidak_jelas",
            "banding_disetujui",
            "banding_ditolak",
            "klaim_disetujui",
            "klaim_ditolak",
        ],
        "bukti_platform" => &["minta_bukti"],
        _ => &[],
    };
    let mut hasil = json!({ "teks": teks, "cara": cara });
    if !dikutip.is_empty()
        && let Some((id, kutipan, hari)) =
            db::kasus::pesan_terkait(tx, ruang.id, nomor, dikutip).await?
    {
        hasil["keputusan_id"] = json!(id.to_string());
        hasil["kutipan"] = json!(kutipan);
        hasil["tanggal"] = json!(hari.to_string());
    }
    Ok(hasil)
}

async fn detail(tx: &mut PgConnection, ruang: &Ruang, id: Uuid) -> Result<Value, Galat> {
    let mut k = db::kasus::rincian(tx, ruang.id, id).await?;
    let jenis = kasus::jenis_dari(k["jenis"].as_str().unwrap_or(""))?;
    let d = if k["jalur"] == "keberatan_pasal_14" {
        PASAL_14
    } else {
        dasar::untuk(jenis)
    };
    k["dasar"] = json!({
        "teks": d.teks, "sumber": d.sumber, "tautan": d.tautan, "dicek": d.dicek,
    });
    k["pertanyaan"] = pertanyaan(tx, ruang, &k).await?;
    Ok(k)
}

pub async fn lihat(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
) -> Result<Json<Value>, Galat> {
    let id = uuid(&id)?;
    let mut db = k.db.acquire().await?;
    Ok(Json(detail(&mut db, &ruang, id).await?))
}

/// Kerangka semua perubahan oleh penjual: kunci ruang, ambil kasus, ubah, sinkron, balas.
macro_rules! ubah_kasus {
    ($k:ident, $ruang:ident, $id:ident, |$tx:ident, $kasus:ident| $aksi:block) => {{
        let id = uuid(&$id)?;
        let mut $tx = $k.db.begin().await?;
        let hari_ini = db::laporan::kunci(&mut $tx, $ruang.id).await?.1;
        let $ruang = Ruang { hari_ini, ..$ruang };
        let $kasus = db::kasus::satu(&mut $tx, $ruang.id, id).await?;
        $aksi
        kasus::segarkan(&mut $tx, &$k.otak, &$ruang).await?;
        let balasan = detail(&mut $tx, &$ruang, id).await?;
        $tx.commit().await?;
        Ok(Json(balasan))
    }};
}

#[derive(Default)]
struct Jawab {
    tetap_ajukan: Option<bool>,
    angka_benar: Option<bool>,
    bukti_dilampirkan: Option<bool>,
    belum_masuk: Option<bool>,
}

/// Tepat satu jawaban, bertipe boolean.
fn baca_jawab(badan: &[u8]) -> Result<Jawab, Galat> {
    let salah = || Galat::MasukanSalah;
    let v: Value = serde_json::from_slice(badan).map_err(|_| salah())?;
    let isian = v.as_object().filter(|o| o.len() == 1).ok_or_else(salah)?;
    let mut j = Jawab::default();
    for (nama, nilai) in isian {
        let nilai = Some(nilai.as_bool().ok_or_else(salah)?);
        match nama.as_str() {
            "tetap_ajukan" => j.tetap_ajukan = nilai,
            "angka_benar" if nilai == Some(true) => j.angka_benar = nilai,
            "belum_masuk" if nilai == Some(true) => j.belum_masuk = nilai,
            "bukti_dilampirkan" if nilai == Some(true) => j.bukti_dilampirkan = nilai,
            _ => return Err(salah()),
        }
    }
    Ok(j)
}

pub async fn jawab(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    ubah_kasus!(k, ruang, id, |tx, kasus| {
        let j = baca_jawab(&badan)?;
        let ditanya = if j.tetap_ajukan.is_some() {
            "pilihan_lewat_tenggat"
        } else if j.angka_benar.is_some() {
            "cek_laporan"
        } else if j.belum_masuk.is_some() {
            "laporan_pencairan"
        } else {
            "bukti_platform"
        };
        if kasus.isi.status != "ditahan" || kasus.isi.butuh.as_deref() != Some(ditanya) {
            return Err(Galat::StatusTidakSah);
        }
        let (id, penjual) = (kasus.id, Pelaku::Penjual);
        if j.tetap_ajukan == Some(false) {
            let sebab = "tidak diajukan karena lewat tenggat";
            kasus::pindah(&mut tx, &ruang, id, Status::Ditutup, penjual, sebab).await?;
        } else if j.tetap_ajukan == Some(true) {
            db::kasus::jawab(&mut tx, ruang.id, id, r#"{"tetap_ajukan":true}"#).await?;
        } else if j.angka_benar == Some(true) {
            db::kasus::jawab(&mut tx, ruang.id, id, r#"{"angka_benar":true}"#).await?;
        } else if j.belum_masuk == Some(true) {
            db::kasus::jawab(&mut tx, ruang.id, id, r#"{"belum_masuk":true}"#).await?;
        } else {
            let sebab = "bukti sudah dilampirkan";
            kasus::pindah(&mut tx, &ruang, id, Status::Siap, penjual, sebab).await?;
        }
    })
}

fn alasan(badan: &[u8]) -> Result<String, Galat> {
    let v: Value = serde_json::from_slice(badan).map_err(|_| Galat::MasukanSalah)?;
    let teks = v["alasan"].as_str().map(str::trim).unwrap_or("");
    if teks.is_empty() || teks.chars().count() > MAKS_ALASAN {
        return Err(Galat::MasukanSalah);
    }
    Ok(teks.to_string())
}

pub async fn tutup(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    ubah_kasus!(k, ruang, id, |tx, kasus| {
        let sebab = alasan(&badan)?;
        let (ke, penjual) = (Status::Ditutup, Pelaku::Penjual);
        kasus::pindah(&mut tx, &ruang, kasus.id, ke, penjual, &sebab).await?;
    })
}

pub async fn buka(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    ubah_kasus!(k, ruang, id, |tx, kasus| {
        let sebab = alasan(&badan)?;
        if kasus.isi.status != "ditutup" {
            return Err(Galat::StatusTidakSah);
        }
        kasus::buka(&mut tx, &ruang, kasus, &sebab).await?;
    })
}

pub async fn ajukan_lagi(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
) -> Result<Json<Value>, Galat> {
    ubah_kasus!(k, ruang, id, |tx, kasus| {
        if kasus.isi.status != "ditolak_platform" {
            return Err(Galat::StatusTidakSah);
        }
        let (ke, penjual) = (Status::Siap, Pelaku::Penjual);
        kasus::pindah(&mut tx, &ruang, kasus.id, ke, penjual, "ajukan lagi").await?;
    })
}

/// Tipe ditentukan dari isinya; header kiriman peramban tidak dipercaya.
pub(super) fn mime(isi: &[u8]) -> Option<&'static str> {
    if isi.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if isi.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if isi.starts_with(b"RIFF") && isi.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

pub async fn foto(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
    badan: Result<Multipart, MultipartRejection>,
) -> Result<Json<Value>, Galat> {
    let mut badan = badan.map_err(|_| Galat::MasukanSalah)?;
    let (mut jenis, mut isi) = (None, None);
    while let Some(bagian) = badan.next_field().await.map_err(galat_unggah)? {
        match bagian.name() {
            Some("jenis") => jenis = Some(bagian.text().await.map_err(galat_unggah)?),
            Some("berkas") => isi = Some(bagian.bytes().await.map_err(galat_unggah)?),
            _ => return Err(Galat::MasukanSalah),
        }
    }
    ubah_kasus!(k, ruang, id, |tx, kasus| {
        let jenis = jenis
            .as_deref()
            .filter(|j| ["foto_timbangan", "lainnya"].contains(j))
            .ok_or(Galat::MasukanSalah)?;
        let isi = isi.as_deref().ok_or(Galat::MasukanSalah)?;
        if isi.len() > MAKS_FOTO_BYTE {
            return Err(Galat::BerkasTerlaluBesar);
        }
        let mime = mime(isi).ok_or(Galat::MasukanSalah)?;
        let terbuka = ["ditahan", "menunggu", "siap"].contains(&kasus.isi.status.as_str());
        if !terbuka || (jenis == "foto_timbangan" && kasus.jenis != "selisih_ongkir") {
            return Err(Galat::StatusTidakSah);
        }
        db::kasus::simpan_foto(&mut tx, ruang.id, kasus.id, jenis, mime, isi).await?;
    })
}

pub async fn berkas(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
) -> Result<Response, Galat> {
    let id = uuid(&id)?;
    let mut db = k.db.acquire().await?;
    let (mime, isi) = db::kasus::foto(&mut db, ruang.id, id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (header::CONTENT_DISPOSITION, "inline".into()),
            (header::CACHE_CONTROL, "private, no-store".into()),
        ],
        isi,
    )
        .into_response())
}
