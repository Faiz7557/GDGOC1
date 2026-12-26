//! Alat penyelidik (AI Engineering bagian 5). Argumen diperiksa ulang di sini; hasilnya
//! ringkas dan teks dari luar selalu dipotong serta dikutip.

use super::{
    Alat,
    baca::{Entri, periksa_entri},
    bersih,
};
use crate::{
    aturan::{Angka, Jenis, JenisKeputusan},
    dasar::{self, PASAL_14},
    db,
    galat::Galat,
    kasus,
    rute::ruang::Ruang,
};
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::collections::HashSet;
use uuid::Uuid;

const MAKS_KUTIPAN: usize = 120;
const MAKS_KASUS: usize = 20;
const MAKS_DAFTAR: usize = 40;

pub struct HasilAlat {
    pub judul: String,
    /// Disimpan di `langkah.hasil` dan sekaligus menjadi jawaban untuk AI.
    pub hasil: Value,
}

fn objek(properti: Value) -> Value {
    let wajib: Vec<&String> = properti.as_object().map_or(vec![], |o| o.keys().collect());
    json!({ "type": "object", "additionalProperties": false, "required": wajib,
            "properties": properti })
}

fn teks_skema() -> Value {
    json!({ "type": "string" })
}

fn daftar_teks() -> Value {
    json!({ "type": "array", "items": { "type": "string" } })
}

const NAMA_JENIS: [&str; 5] = [
    "banding_menang",
    "pesanan_gagal",
    "klaim_belum_cair",
    "pph_agustus",
    "selisih_ongkir",
];

pub const DAFTAR: &[Alat] = &[
    Alat {
        nama: "buat_rencana",
        keterangan: "Simpan dan tampilkan rencana kerja, 3 sampai 6 langkah.",
        parameter: || objek(json!({ "langkah": daftar_teks() })),
    },
    Alat {
        nama: "lihat_petunjuk",
        keterangan: "Cari semua dugaan potongan salah di laporan dan lihat daftar kasusnya.",
        parameter: || objek(json!({})),
    },
    Alat {
        nama: "lihat_pesanan",
        keterangan: "Komponen, penyesuaian, status, dan keputusan satu pesanan.",
        parameter: || objek(json!({ "nomor": teks_skema() })),
    },
    Alat {
        nama: "cari_pesan",
        keterangan: "Paling banyak lima pesan platform, disaring nomor pesanan atau kata.",
        parameter: || {
            objek(json!({ "nomor": { "type": ["string","null"] },
                          "kata": { "type": ["string","null"] } }))
        },
    },
    Alat {
        nama: "cek_aturan",
        keterangan: "Dasar aturan satu jenis kasus.",
        parameter: || objek(json!({ "jenis": { "type": "string", "enum": NAMA_JENIS } })),
    },
    Alat {
        nama: "periksa_kasus",
        keterangan: "Mesin aturan menentukan status kasus, paling banyak 20 sekaligus.",
        parameter: || objek(json!({ "kasus_ids": daftar_teks() })),
    },
    Alat {
        nama: "tafsirkan_pesan",
        keterangan: "Catat arti pesan yang keputusannya masih tidak_jelas.",
        parameter: || {
            objek(json!({
                "keputusan_id": teks_skema(),
                "jenis": { "type": "string", "enum": ["banding_disetujui","banding_ditolak",
                    "klaim_disetujui","klaim_ditolak","keberatan_disetujui","keberatan_ditolak",
                    "minta_bukti","bukan_keputusan"] },
                "alasan": teks_skema() }))
        },
    },
    Alat {
        nama: "minta_bukti",
        keterangan: "Tanyakan bukti kepada penjual untuk kasus ditahan, tanpa angka.",
        parameter: || objek(json!({ "kasus_id": teks_skema(), "pertanyaan": teks_skema() })),
    },
    Alat {
        nama: "susun_surat",
        keterangan: "Susun surat untuk kasus siap atau tanpa_jawaban, narasi tanpa angka.",
        parameter: || objek(json!({ "kasus_id": teks_skema(), "narasi": teks_skema() })),
    },
    Alat {
        nama: "kirim_surat",
        keterangan: "Kirim surat yang sudah disetujui penjual.",
        parameter: || objek(json!({ "kasus_id": teks_skema() })),
    },
    Alat {
        nama: "selesai",
        keterangan: "Tutup pekerjaan dengan ringkasan tanpa angka.",
        parameter: || objek(json!({ "ringkasan": teks_skema() })),
    },
];

/// Teks dari luar: dipotong dan dibungkus tanda kutip sebelum dilihat AI.
fn kutip(teks: &str) -> String {
    let isi: String = teks
        .chars()
        .map(|c| match c {
            '"' => '\'',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(MAKS_KUTIPAN)
        .collect();
    format!("\"{isi}\"")
}

fn memuat_angka(teks: &str) -> bool {
    teks.chars().any(char::is_numeric)
        || teks.split(|c: char| !c.is_alphabetic()).any(|k| {
            ["rp", "rupiah", "juta", "jt", "ribu", "rb"]
                .iter()
                .any(|s| k.eq_ignore_ascii_case(s))
        })
}

/// Untuk teks AI yang dibaca penjual. Nomor pesanan ruang ini boleh ditulis.
fn larangan(teks: &str, nomor: &HashSet<String>) -> Option<Value> {
    let sisa: Vec<&str> = teks
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .filter(|t| !nomor.contains(t.trim_matches('-')))
        .collect();
    let sisa = sisa.join(" ");
    if memuat_angka(&sisa) {
        return Some(tanpa_angka());
    }
    sisa.split(|c: char| !c.is_alphabetic())
        .any(|k| k.eq_ignore_ascii_case("pasti") || k.eq_ignore_ascii_case("dijamin"))
        .then(|| galat("memuat_janji", "Tulis ulang tanpa menjanjikan hasil."))
}

fn galat(kode: &str, saran: &str) -> Value {
    json!({ "galat": kode, "saran": saran, "teks": "Langkah ini belum berhasil." })
}

fn tidak_ada() -> Value {
    galat("tidak_ada", "Pakai id atau nomor dari hasil alat.")
}

fn salah() -> Value {
    galat("argumen_salah", "Ikuti skema argumen alat.")
}

fn tanpa_angka() -> Value {
    galat("memuat_angka", "Tulis ulang tanpa angka dan tanpa rupiah.")
}

fn isian<'a>(a: &'a Value, nama: &str, maks: usize) -> Option<&'a str> {
    a[nama]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty() && t.chars().count() <= maks)
}

pub async fn jalankan(
    tx: &mut PgConnection,
    ruang: &Ruang,
    jalan_id: Uuid,
    nama: &str,
    argumen: &str,
) -> Result<HasilAlat, Galat> {
    let mut a: Value = serde_json::from_str(argumen).unwrap_or(Value::Null);
    bersih(&mut a);
    let mut judul = match nama {
        "buat_rencana" => "Menyusun rencana",
        "lihat_petunjuk" => "Mencari potongan yang mungkin salah",
        "lihat_pesanan" => "Melihat pesanan",
        "cari_pesan" => "Mencari pesan",
        "cek_aturan" => "Mengecek aturan",
        "periksa_kasus" => "Memeriksa kasus",
        "tafsirkan_pesan" => "Menafsirkan pesan",
        "minta_bukti" => "Meminta bukti",
        "susun_surat" => "Menyusun surat",
        "kirim_surat" => "Mengirim surat",
        "selesai" => "Selesai",
        _ => "Langkah tidak dikenal",
    }
    .to_string();
    let hasil = match nama {
        _ if !a.is_object() => salah(),
        "buat_rencana" => rencana(tx, ruang, jalan_id, &a).await?,
        "lihat_petunjuk" => petunjuk(tx, ruang).await?,
        "lihat_pesanan" => match isian(&a, "nomor", 40) {
            Some(nomor) => {
                let h = pesanan(tx, ruang, nomor).await?;
                if h.get("galat").is_none() {
                    judul = format!("Melihat pesanan {nomor}");
                }
                h
            }
            None => salah(),
        },
        "cari_pesan" => pesan(tx, ruang, &a).await?,
        "cek_aturan" => aturan(&a),
        "periksa_kasus" => match daftar_id(&a["kasus_ids"]) {
            Some(ids) => periksa(tx, ruang, &ids).await?,
            None => tidak_ada(),
        },
        "tafsirkan_pesan" => tafsirkan(tx, ruang, &a).await?,
        "minta_bukti" => bukti(tx, ruang, &a).await?,
        // Dipasang di tugas 11.
        "susun_surat" | "kirim_surat" => galat(
            "belum_tersedia",
            "Lewati surat. Lanjutkan kasus lain atau panggil selesai.",
        ),
        "selesai" => selesai(tx, ruang, jalan_id, &a).await?,
        _ => galat("alat_tidak_dikenal", "Pakai alat yang tersedia."),
    };
    Ok(HasilAlat { judul, hasil })
}

async fn selesai(
    tx: &mut PgConnection,
    ruang: &Ruang,
    jalan_id: Uuid,
    a: &Value,
) -> Result<Value, Galat> {
    let Some(r) = isian(a, "ringkasan", 500) else {
        return Ok(salah());
    };
    if let Some(g) = larangan(r, &db::kasus::nomor_ruang(tx, ruang.id).await?) {
        return Ok(g);
    }
    if !db::jalan::sudah_lihat_petunjuk(tx, ruang.id, jalan_id).await? {
        return Ok(galat(
            "belum_diperiksa",
            "Panggil lihat_petunjuk dulu, baru selesai.",
        ));
    }
    db::jalan::selesaikan(tx, ruang.id, jalan_id).await?;
    Ok(json!({ "teks": r }))
}

async fn rencana(
    tx: &mut PgConnection,
    ruang: &Ruang,
    jalan_id: Uuid,
    a: &Value,
) -> Result<Value, Galat> {
    let Some(langkah) = a["langkah"]
        .as_array()
        .filter(|l| (3..=6).contains(&l.len()))
    else {
        return Ok(salah());
    };
    let nomor = db::kasus::nomor_ruang(tx, ruang.id).await?;
    let mut rapi = Vec::new();
    for l in langkah {
        let Some(t) = l.as_str().map(str::trim).filter(|t| !t.is_empty()) else {
            return Ok(salah());
        };
        if let Some(g) = larangan(t, &nomor) {
            return Ok(g);
        }
        rapi.push(t.chars().take(MAKS_KUTIPAN).collect::<String>());
    }
    db::jalan::simpan_rencana(tx, ruang.id, jalan_id, &json!(rapi)).await?;
    Ok(json!({ "teks": rapi.join("; ") }))
}

async fn petunjuk(tx: &mut PgConnection, ruang: &Ruang) -> Result<Value, Galat> {
    kasus::sinkron(tx, ruang).await?;
    let r = db::kasus::ringkasan(tx, ruang.id).await?;
    let mut semua = r["kasus"].as_array().cloned().unwrap_or_default();
    let jumlah = semua.len();
    // Yang masih bisa dikerjakan didahulukan bila daftarnya dipotong.
    semua.sort_by_key(|k| {
        !["ditahan", "siap", "tanpa_jawaban"].contains(&k["status"].as_str().unwrap_or(""))
    });
    let daftar: Vec<Value> = semua
        .iter()
        .take(MAKS_DAFTAR)
        .map(|k| {
            json!({ "id": k["id"], "nomor": k["nomor_pesanan"], "jenis": k["jenis"],
                    "status": k["status"], "butuh": k["butuh"] })
        })
        .collect();
    Ok(json!({ "teks": format!("{jumlah} kasus dicatat."), "kasus": daftar }))
}

async fn pesanan(tx: &mut PgConnection, ruang: &Ruang, nomor: &str) -> Result<Value, Galat> {
    let Some(id) = db::jalan::pesanan(tx, ruang.id, nomor).await? else {
        return Ok(tidak_ada());
    };
    let d = db::kasus::data_pesanan(tx, ruang.id, id).await?;
    let angka = |daftar: &[Angka]| -> Vec<Value> {
        daftar
            .iter()
            .take(30)
            .map(|x| {
                json!({ "nama": kutip(&x.nama), "alasan": (!x.alasan.is_empty()).then(|| kutip(&x.alasan)),
                        "rupiah": x.jumlah.0, "tanggal": x.tanggal.map(|t| t.to_string()) })
            })
            .collect()
    };
    let keputusan: Vec<Value> = db::jalan::cari_pesan(tx, ruang.id, Some(nomor), None)
        .await?
        .iter()
        .map(ringkas_pesan)
        .collect();
    let kasus: Vec<Value> = db::kasus::semua(tx, ruang.id)
        .await?
        .iter()
        .filter(|k| k.pesanan_id == Some(id))
        .map(|k| {
            json!({ "id": k.id.to_string(), "jenis": k.jenis, "status": k.isi.status,
                    "butuh": k.isi.butuh })
        })
        .collect();
    Ok(json!({
        "teks": format!("Rincian {nomor} dibaca."),
        "status": d.status.as_deref().map(kutip),
        "komponen": angka(&d.komponen),
        "penyesuaian": angka(&d.penyesuaian),
        "keputusan": keputusan,
        "kasus": kasus,
    }))
}

fn ringkas_pesan(p: &db::jalan::Pesan) -> Value {
    json!({ "keputusan_id": p.keputusan_id.to_string(), "nomor": p.nomor_pesanan,
            "arti": p.jenis, "tanggal": p.tanggal.to_string(), "kutipan": kutip(&p.kutipan) })
}

async fn pesan(tx: &mut PgConnection, ruang: &Ruang, a: &Value) -> Result<Value, Galat> {
    let (nomor, kata) = (isian(a, "nomor", 40), isian(a, "kata", 60));
    let pesan = db::jalan::cari_pesan(tx, ruang.id, nomor, kata).await?;
    Ok(json!({
        "teks": format!("{} pesan ditemukan.", pesan.len()),
        "pesan": pesan.iter().map(ringkas_pesan).collect::<Vec<_>>(),
    }))
}

fn aturan(a: &Value) -> Value {
    let Some(Ok(jenis)) = a["jenis"].as_str().map(kasus::jenis_dari) else {
        return salah();
    };
    let mut daftar = vec![dasar::untuk(jenis)];
    if matches!(jenis, Jenis::BandingMenang | Jenis::PesananGagal) {
        daftar.push(PASAL_14);
    }
    json!({
        "teks": daftar[0].teks,
        "dasar": daftar.iter().map(|d| json!({ "teks": d.teks, "sumber": d.sumber, "dicek": d.dicek }))
            .collect::<Vec<_>>(),
    })
}

fn daftar_id(v: &Value) -> Option<Vec<Uuid>> {
    let daftar = v
        .as_array()
        .filter(|d| (1..=MAKS_KASUS).contains(&d.len()))?;
    daftar
        .iter()
        .map(|x| x.as_str().and_then(|t| Uuid::parse_str(t).ok()))
        .collect()
}

pub(super) fn hitungan(kasus: &[db::kasus::Kasus]) -> String {
    let hitung = |s: &str| kasus.iter().filter(|k| k.isi.status == s).count();
    format!(
        "{} siap ditagih, {} perlu jawabanmu, {} tidak ditagih.",
        hitung("siap"),
        hitung("ditahan"),
        hitung("tidak_ditagih")
    )
}

/// Juga dipakai mode aturan untuk semua kasus sekaligus, tanpa batas 20.
pub(super) async fn periksa(
    tx: &mut PgConnection,
    ruang: &Ruang,
    ids: &[Uuid],
) -> Result<Value, Galat> {
    let milik = db::kasus::semua(tx, ruang.id).await?;
    if ids.iter().any(|id| milik.iter().all(|k| k.id != *id)) {
        return Ok(tidak_ada());
    }
    kasus::sinkron(tx, ruang).await?;
    let diminta: Vec<_> = db::kasus::semua(tx, ruang.id)
        .await?
        .into_iter()
        .filter(|k| ids.contains(&k.id))
        .collect();
    let teks = hitungan(&diminta);
    let daftar: Vec<Value> = diminta
        .iter()
        .take(MAKS_KASUS)
        .map(|k| {
            json!({ "id": k.id.to_string(), "status": k.isi.status, "nominal": k.isi.nominal,
                    "butuh": k.isi.butuh, "alasan": k.isi.alasan })
        })
        .collect();
    Ok(json!({ "teks": teks, "kasus": daftar }))
}

async fn tafsirkan(tx: &mut PgConnection, ruang: &Ruang, a: &Value) -> Result<Value, Galat> {
    let id = a["keputusan_id"]
        .as_str()
        .and_then(|t| Uuid::parse_str(t).ok());
    let jenis = a["jenis"]
        .as_str()
        .and_then(db::kasus::arti_dari)
        .filter(|j| *j != JenisKeputusan::TidakJelas);
    let (Some(id), Some(jenis)) = (id, jenis) else {
        return Ok(if id.is_none() { tidak_ada() } else { salah() });
    };
    let Some(lama) = db::jalan::keputusan(tx, ruang.id, id).await? else {
        return Ok(tidak_ada());
    };
    if !lama.aktif || lama.jenis != "tidak_jelas" || lama.dibaca_oleh == "penjual" {
        return Ok(galat(
            "bukan_tidak_jelas",
            "Hanya pesan yang belum jelas dan belum dikoreksi penjual yang bisa ditafsirkan.",
        ));
    }
    let entri = periksa_entri(
        &lama.teks,
        lama.tanggal,
        Entri {
            nomor_pesanan: Some(lama.nomor_pesanan.clone()),
            jenis,
            nominal: None,
            janji_hari_kerja: None,
            janji_sampai: None,
            kutipan: lama.kutipan,
        },
    );
    // Arti yang tidak memutuskan akan menghidupkan lagi persetujuan yang lebih lama.
    let menghidupkan =
        matches!(
            jenis,
            JenisKeputusan::BukanKeputusan | JenisKeputusan::MintaBukti
        ) && db::jalan::ada_persetujuan(tx, ruang.id, &lama.nomor_pesanan, lama.tanggal).await?;
    if entri.jenis != jenis || menghidupkan {
        return Ok(galat(
            "bertentangan_dengan_pesan",
            "Arti itu tidak didukung kalimat pesannya. Minta bukti ke penjual.",
        ));
    }
    db::jalan::matikan_keputusan(tx, ruang.id, id).await?;
    let baru = [(lama.dokumen_id, lama.tanggal, entri)];
    db::kasus::simpan_keputusan(tx, ruang.id, &baru, &[lama.dokumen_id], "ai").await?;
    kasus::sinkron(tx, ruang).await?;
    let alasan = a["alasan"].as_str().filter(|t| !memuat_angka(t));
    Ok(json!({
        "teks": format!("Pesan tentang {} sudah dicatat.", lama.nomor_pesanan),
        "arti": a["jenis"],
        "alasan": alasan.map(kutip),
    }))
}

async fn bukti(tx: &mut PgConnection, ruang: &Ruang, a: &Value) -> Result<Value, Galat> {
    let Some(id) = a["kasus_id"].as_str().and_then(|t| Uuid::parse_str(t).ok()) else {
        return Ok(tidak_ada());
    };
    let Some(pertanyaan) = isian(a, "pertanyaan", 300) else {
        return Ok(salah());
    };
    let kasus = match db::kasus::satu(tx, ruang.id, id).await {
        Ok(k) => k,
        Err(Galat::TidakAda) => return Ok(tidak_ada()),
        Err(e) => return Err(e),
    };
    if kasus.isi.status != "ditahan" {
        return Ok(galat(
            "bukan_ditahan",
            "Hanya kasus ditahan yang bisa ditanya.",
        ));
    }
    if let Some(g) = larangan(pertanyaan, &db::kasus::nomor_ruang(tx, ruang.id).await?) {
        return Ok(g);
    }
    db::jalan::catatan(tx, ruang.id, id, pertanyaan).await?;
    Ok(json!({ "teks": pertanyaan }))
}
