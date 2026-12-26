//! Alat penyelidik (AI Engineering bagian 5). Argumen diperiksa ulang di sini; hasilnya
//! ringkas dan teks dari luar selalu dipotong serta dikutip.

use super::{
    Alat,
    baca::{Entri, baca_aturan, diputuskan, periksa_entri},
    bersih,
};
use crate::{
    aturan::{Angka, Jenis, JenisKeputusan},
    dasar::{self, PASAL_14},
    db,
    galat::Galat,
    kasus::{self, Pelaku},
    rute::{kasus::tanggal, ruang::Ruang},
    samar::samar,
    surat::{self, Cela, Penulis},
};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use std::collections::HashSet;
use uuid::Uuid;

const MAKS_KUTIPAN: usize = 120;
/// R41: cukup untuk satu panggilan, tanpa membuat satu langkah terlalu besar.
const MAKS_KELOMPOK: usize = 6;

/// Surat templat per langkah di mode tanpa AI.
pub(super) const MAKS_SURAT: usize = 50;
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
        keterangan: "Mesin aturan menentukan status kasus, paling banyak 6 sekaligus.",
        parameter: || objek(json!({ "kasus_ids": daftar_teks() })),
    },
    Alat {
        nama: "tafsirkan_pesan",
        keterangan: "Catat arti pesan yang keputusannya masih tidak_jelas. Ditolak bila hanya \
                     penjual yang boleh memutuskan.",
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
        keterangan: "Tanyakan bukti kepada penjual untuk sampai 6 kasus ditahan sekaligus, \
                     tanpa angka.",
        parameter: || {
            let satu = objek(json!({ "kasus_id": teks_skema(), "pertanyaan": teks_skema() }));
            objek(json!({ "daftar": { "type": "array", "items": satu } }))
        },
    },
    Alat {
        nama: "susun_surat",
        keterangan: "Susun surat untuk sampai 6 kasus siap atau tanpa_jawaban sekaligus. Narasi \
                     sopan, huruf biasa, tanpa angka, janji, atau ancaman.",
        parameter: || {
            let satu = objek(json!({ "kasus_id": teks_skema(), "narasi": teks_skema() }));
            objek(json!({ "daftar": { "type": "array", "items": satu } }))
        },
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
    let isi: String = samar(teks)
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

/// Untuk teks AI yang dibaca penjual. Nomor pesanan ruang ini boleh ditulis.
fn larangan(teks: &str, nomor: &HashSet<String>) -> Option<Value> {
    let huruf = |c: char| c.is_alphanumeric() || c == '-';
    let sisa: String = teks
        .split_inclusive(|c| !huruf(c))
        .map(|p| {
            let inti = p.trim_end_matches(|c| !huruf(c)).trim_matches('-');
            if nomor.contains(inti) {
                p.replacen(inti, "", 1)
            } else {
                p.to_string()
            }
        })
        .collect();
    Some(match surat::saring(&sisa)? {
        Cela::Angka => tanpa_angka(),
        Cela::Karakter(c) => galat("karakter_asing", surat::sebut_tanda(c)),
        Cela::Janji => galat("memuat_janji", "Tulis ulang tanpa menjanjikan hasil."),
        Cela::Ancaman => galat("memuat_ancaman", "Tulis ulang tanpa ancaman."),
    })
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
        "cari_pesan" => {
            // Hanya nomor yang dikenal; teks karangan AI tidak jadi judul.
            let nomor = a["nomor"].as_str().unwrap_or("");
            if db::kasus::nomor_ruang(tx, ruang.id).await?.contains(nomor) {
                judul = format!("Mencari pesan {nomor}");
            }
            pesan(tx, ruang, &a).await?
        }
        "cek_aturan" => aturan(&a),
        "periksa_kasus" => match kelompok(&a["kasus_ids"]) {
            Some(d) => {
                let ids: Vec<String> = d
                    .iter()
                    .map(|x| x.as_str().unwrap_or("").to_string())
                    .collect();
                let ids_teks = ids.iter().map(String::as_str);
                judul = sebut(tx, ruang, &judul, "Memeriksa", ids_teks).await?;
                periksa(tx, ruang, &ids).await?
            }
            None => salah(),
        },
        "tafsirkan_pesan" => tafsirkan(tx, ruang, &a).await?,
        "minta_bukti" => match kelompok(&a["daftar"]) {
            Some(d) => {
                let ids = d.iter().filter_map(|x| x["kasus_id"].as_str());
                judul = sebut(tx, ruang, &judul, "Meminta bukti", ids).await?;
                minta(tx, ruang, d).await?
            }
            None => salah(),
        },
        "susun_surat" => match kelompok(&a["daftar"]) {
            Some(d) => {
                let ids = d.iter().filter_map(|x| x["kasus_id"].as_str());
                judul = sebut(tx, ruang, &judul, "Menyusun surat", ids).await?;
                susun(tx, ruang, jalan_id, d).await?
            }
            None => salah(),
        },
        "kirim_surat" => {
            let id = a["kasus_id"].as_str().into_iter();
            judul = sebut(tx, ruang, &judul, "Mengirim surat", id).await?;
            kirim(tx, ruang, &a).await?
        }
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
    // Buktinya disertakan supaya kasus biasa tidak perlu digali satu per satu.
    let mut daftar = Vec::new();
    for k in semua.iter().take(MAKS_DAFTAR) {
        let pesan = match k["nomor_pesanan"].as_str() {
            Some(n) => db::jalan::cari_pesan(tx, ruang.id, Some(n), None).await?,
            None => vec![],
        };
        let jumlah_pesan = pesan.first().map_or(0, |p| p.jumlah);
        let bukti: Vec<Value> = pesan
            .iter()
            .take(2)
            .map(|p| {
                json!({ "keputusan_id": p.keputusan_id.to_string(), "arti": p.jenis,
                        "kutipan": kutip(&p.kutipan) })
            })
            .collect();
        daftar.push(
            json!({ "id": k["id"], "nomor": k["nomor_pesanan"], "jenis": k["jenis"],
                    "status": k["status"], "butuh": k["butuh"], "pesan": jumlah_pesan,
                    "bukti": bukti }),
        );
    }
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
        "teks": format!("{} pesan ditemukan.", pesan.first().map_or(0, |p| p.jumlah)),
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

fn kelompok(v: &Value) -> Option<&Vec<Value>> {
    v.as_array()
        .filter(|d| (1..=MAKS_KELOMPOK).contains(&d.len()))
}

/// Alasan sehari-hari satu kasus; kalimatnya sama dengan daftar di meja kerja.
fn keterangan(isi: &db::kasus::Isi) -> String {
    let kode = isi.butuh.as_deref().or(isi.alasan.as_deref());
    match kode.unwrap_or(&isi.status) {
        "keputusan" => "belum ada keputusan banding",
        "arti_pesan" => "arti pesan belum jelas",
        "nominal" => "jumlah yang disetujui belum diketahui",
        "foto_timbangan" => "butuh foto timbangan",
        "laporan_agustus_september" => "butuh laporan Agustus sampai September",
        "pilihan_lewat_tenggat" => "lewat batas klaim, menunggu pilihanmu",
        "cek_laporan" => "angka di laporan perlu dicek",
        "bukti_platform" => "platform minta bukti tambahan",
        "laporan_pencairan" => "butuh laporan pencairan",
        "sudah_dikembalikan" => "uangnya sudah dikembalikan",
        "banding_kalah" => "banding ditolak",
        "keputusan_dibatalkan" => "keputusan banding dibatalkan",
        "pengembalian_sebagian" => "dana dikembalikan sebagian ke pembeli",
        "pesanan_berhasil" => "pesanan berhasil, potongan wajar",
        "tidak_ada_potongan" => "tidak ada potongan",
        "siap" => "siap ditagih",
        "menunggu" => "menunggu janji platform",
        lain => return lain.replace('_', " "),
    }
    .into()
}

/// "Memeriksa kasus" menjadi "Memeriksa SIM-1006, SIM-1007" bila kasusnya dikenal.
async fn sebut<'a>(
    tx: &mut PgConnection,
    ruang: &Ruang,
    judul: &str,
    kerja: &str,
    ids: impl Iterator<Item = &'a str>,
) -> Result<String, Galat> {
    let ids: Vec<Uuid> = ids.filter_map(|t| Uuid::parse_str(t).ok()).collect();
    let nomor = db::surat::sebutan(tx, ruang.id, &ids).await?;
    if nomor.is_empty() {
        return Ok(judul.to_string());
    }
    Ok(format!("{kerja} {}", deret(&nomor)))
}

fn deret(nomor: &[String]) -> String {
    match nomor {
        [a, b, c, lain @ ..] if !lain.is_empty() => {
            format!("{a}, {b}, {c}, dan {} lainnya", lain.len())
        }
        semua => semua.join(", "),
    }
}

async fn susun(
    tx: &mut PgConnection,
    ruang: &Ruang,
    jalan_id: Uuid,
    daftar: &[Value],
) -> Result<Value, Galat> {
    let (mut disusun, mut ditolak, mut rincian) = (Vec::new(), Vec::new(), Vec::new());
    for satu in daftar {
        let teks = satu["kasus_id"].as_str().unwrap_or("");
        let mut gagal = |kode: &str, saran: &str| {
            rincian.push(json!({ "kasus_id": teks, "galat": kode, "saran": saran }));
        };
        let Ok(id) = Uuid::parse_str(teks) else {
            gagal("tidak_ada", "Pakai id dari hasil alat.");
            continue;
        };
        let jenis = match db::kasus::satu(tx, ruang.id, id).await {
            Ok(k) => kasus::jenis_dari(&k.jenis)?,
            Err(Galat::TidakAda) => {
                gagal("tidak_ada", "Pakai id dari hasil alat.");
                continue;
            }
            Err(e) => return Err(e),
        };
        // Suntingan penjual tidak ditimpa; paling-paling disegarkan mengikuti datanya.
        let lama = db::surat::terakhir(tx, ruang.id, id).await?;
        if lama.is_some_and(|s| s.ditulis_oleh == "penjual" && !s.terkirim) {
            surat::segarkan(tx, ruang, id).await?;
            gagal(
                "sudah_disunting_penjual",
                "Biarkan surat milik penjual ini.",
            );
            continue;
        }
        let narasi = satu["narasi"].as_str().unwrap_or("");
        let mut hasil = susun_satu(tx, ruang, id, narasi, Penulis::Ai).await;
        if matches!(hasil, Err(Galat::NarasiDitolak(_))) {
            if db::surat::pernah_ditolak(tx, ruang.id, jalan_id, teks).await? {
                let templat = surat::templat(jenis);
                hasil = susun_satu(tx, ruang, id, templat, Penulis::Templat).await;
            } else {
                ditolak.push(teks);
            }
        }
        match hasil {
            Ok(()) => disusun.push(id),
            Err(Galat::NarasiDitolak(_)) => gagal(
                "narasi_ditolak",
                "Tulis ulang tanpa angka, janji hasil, atau ancaman.",
            ),
            Err(Galat::StatusTidakSah) => {
                gagal("bukan_siap", "Hanya kasus siap atau tanpa_jawaban.")
            }
            Err(e) => return Err(e),
        }
    }
    if disusun.is_empty() {
        let kode = rincian
            .first()
            .map_or(json!("tidak_ada"), |r| r["galat"].clone());
        return Ok(
            json!({ "galat": kode, "teks": "Belum ada surat yang disusun.",
                      "ditolak": ditolak, "rincian": rincian }),
        );
    }
    let nomor = db::surat::sebutan(tx, ruang.id, &disusun).await?;
    Ok(json!({
        "teks": format!("{} surat disusun: {}.", nomor.len(), deret(&nomor)),
        "disusun": disusun.iter().map(Uuid::to_string).collect::<Vec<_>>(),
        "ditolak": ditolak,
        "rincian": rincian,
    }))
}

/// Kasus yang gagal tidak boleh meninggalkan perubahan status; kasus lain tetap jalan.
async fn susun_satu(
    tx: &mut PgConnection,
    ruang: &Ruang,
    id: Uuid,
    narasi: &str,
    penulis: Penulis,
) -> Result<(), Galat> {
    let mut titik = tx.begin().await?;
    surat::susun(&mut titik, ruang, id, narasi, penulis).await?;
    titik.commit().await?;
    Ok(())
}

/// Mode tanpa AI: narasi templat untuk kasus siap, tanpa menimpa surat yang sudah ada.
pub(super) async fn susun_templat(
    tx: &mut PgConnection,
    ruang: &Ruang,
    sesudah: Option<Uuid>,
) -> Result<Value, Galat> {
    // Sekali untuk semua; per kasus terlalu lama di ruang besar.
    kasus::sinkron(tx, ruang).await?;
    let semua = db::kasus::semua(tx, ruang.id).await?;
    // Menurut id terakhir, bukan jumlah yang dilewati: daftar `siap` bisa berubah antarlangkah.
    let mut siap: Vec<_> = semua
        .iter()
        .filter(|k| k.isi.status == "siap" && sesudah.is_none_or(|s| k.id > s))
        .collect();
    siap.sort_by_key(|k| k.id);
    let sampai = (siap.len() > MAKS_SURAT).then(|| siap[MAKS_SURAT - 1].id.to_string());
    let mut tersusun = Vec::new();
    for k in siap.into_iter().take(MAKS_SURAT) {
        if surat::siapkan_templat(tx, ruang, k).await? {
            tersusun.push(k.id);
        }
    }
    let nomor = db::surat::sebutan(tx, ruang.id, &tersusun).await?;
    let teks = if nomor.is_empty() {
        "Tidak ada surat yang perlu disusun.".into()
    } else {
        format!("{} surat siap ditinjau: {}.", nomor.len(), deret(&nomor))
    };
    Ok(json!({ "teks": teks, "sampai": sampai }))
}

/// Tanpa izin penjual tidak ada yang terkirim; izinnya sendiri tidak bisa dibuat dari sini.
async fn kirim(tx: &mut PgConnection, ruang: &Ruang, a: &Value) -> Result<Value, Galat> {
    let Some(id) = a["kasus_id"].as_str().and_then(|t| Uuid::parse_str(t).ok()) else {
        return Ok(tidak_ada());
    };
    let hasil = surat::kirim(tx, ruang, id, "platform_tiruan", ruang.hari_ini).await;
    Ok(match hasil {
        Ok(k) => json!({ "teks": format!(
            "Surat dikirim ke platform tiruan. Batas tanggapan {}.",
            tanggal(&k.batas_tanggapan.to_string())
        ) }),
        Err(Galat::TidakAda) => tidak_ada(),
        Err(Galat::SudahTerkirim) => galat("sudah_terkirim", "Surat ini sudah dikirim."),
        Err(Galat::StatusTidakSah) => galat(
            "menunggu_persetujuan",
            "Penjual harus menyetujui suratnya dulu.",
        ),
        Err(Galat::SuratBerubah) => {
            let sebab = "datanya berubah sebelum dikirim";
            surat::batal(tx, ruang, id, Pelaku::Sistem, sebab).await?;
            kasus::sinkron(tx, ruang).await?;
            surat::segarkan(tx, ruang, id).await?;
            json!({ "galat": "putusan_berubah", "saran": "Periksa kasusnya lagi.",
                    "teks": "Surat tidak dikirim karena datanya berubah sejak disetujui. \
                             Tinjau lagi, lalu setujui." })
        }
        Err(e) => return Err(e),
    })
}

pub(super) fn hitungan(kasus: &[db::kasus::Kasus]) -> String {
    let hitung = |s: &str| kasus.iter().filter(|k| k.isi.status == s).count();
    let mut teks = format!(
        "{} siap ditagih, {} perlu jawabanmu, {} tidak ditagih",
        hitung("siap"),
        hitung("ditahan"),
        hitung("tidak_ditagih")
    );
    for s in [
        "menunggu",
        "disetujui",
        "terkirim",
        "tanpa_jawaban",
        "dijanjikan",
        "ditolak_platform",
        "kembali",
        "ditutup",
    ] {
        let n = hitung(s);
        if n > 0 {
            teks += &format!(", {n} {}", s.replace('_', " "));
        }
    }
    teks + "."
}

/// Juga dipakai mode aturan untuk semua kasus sekaligus, tanpa batas kelompok. Id yang rusak
/// atau bukan milik ruang ini ditolak satu per satu.
pub(super) async fn periksa(
    tx: &mut PgConnection,
    ruang: &Ruang,
    diminta: &[String],
) -> Result<Value, Galat> {
    let milik = db::kasus::semua(tx, ruang.id).await?;
    let (mut ids, mut ditolak) = (Vec::new(), Vec::new());
    for t in diminta {
        match Uuid::parse_str(t) {
            Ok(id) if milik.iter().any(|k| k.id == id) => ids.push(id),
            _ => ditolak.push(t),
        }
    }
    if ids.is_empty() && !diminta.is_empty() {
        return Ok(tidak_ada());
    }
    kasus::sinkron(tx, ruang).await?;
    let diperiksa: Vec<_> = db::kasus::semua(tx, ruang.id)
        .await?
        .into_iter()
        .filter(|k| ids.contains(&k.id))
        .collect();
    let teks = if diperiksa.len() > 3 {
        hitungan(&diperiksa)
    } else {
        let mut baris = Vec::new();
        for k in &diperiksa {
            let nomor = db::surat::sebutan(tx, ruang.id, &[k.id]).await?.concat();
            baris.push(format!("{nomor}: {}.", keterangan(&k.isi)));
        }
        baris.sort();
        baris.join(" ")
    };
    let daftar: Vec<Value> = diperiksa
        .iter()
        .take(MAKS_DAFTAR)
        .map(|k| {
            json!({ "id": k.id.to_string(), "status": k.isi.status, "nominal": k.isi.nominal,
                    "butuh": k.isi.butuh, "alasan": k.isi.alasan })
        })
        .collect();
    Ok(json!({ "teks": teks, "kasus": daftar, "ditolak": ditolak }))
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
    // R60: pola kata tegas tetapi tersimpan tidak_jelas berarti pembaca AI berbeda pendapat,
    // dan itu hanya boleh diputus penjual.
    let dikenal = db::kasus::nomor_ruang(tx, ruang.id).await?;
    let beda_pendapat = baca_aturan(&lama.teks, lama.tanggal, &dikenal)
        .iter()
        .any(|e| e.nomor_pesanan.as_deref() == Some(&lama.nomor_pesanan) && diputuskan(e.jenis));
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
        &db::jalan::sudah_dikirim(tx, ruang.id, lama.dokumen_id).await?,
    );
    // Arti yang tidak memutuskan akan menghidupkan lagi persetujuan yang lebih lama.
    let menghidupkan =
        matches!(
            jenis,
            JenisKeputusan::BukanKeputusan | JenisKeputusan::MintaBukti
        ) && db::jalan::ada_persetujuan(tx, ruang.id, &lama.nomor_pesanan, lama.tanggal).await?;
    // Selain ditolak, pemeriksa hanya boleh membetulkan arti memihak tanpa pokok (R52).
    if entri.jenis == JenisKeputusan::TidakJelas || menghidupkan || beda_pendapat {
        return Ok(galat(
            "bertentangan_dengan_pesan",
            "Arti itu tidak didukung kalimat pesannya. Minta bukti ke penjual.",
        ));
    }
    let arti = db::kasus::nama_arti(entri.jenis);
    db::jalan::matikan_keputusan(tx, ruang.id, id).await?;
    let baru = [(lama.dokumen_id, lama.tanggal, entri)];
    db::kasus::simpan_keputusan(tx, ruang.id, &baru, &[lama.dokumen_id], "ai").await?;
    kasus::sinkron(tx, ruang).await?;
    let alasan = a["alasan"]
        .as_str()
        .filter(|t| surat::saring(t) != Some(Cela::Angka));
    Ok(json!({
        "teks": format!("Pesan tentang {} sudah dicatat.", lama.nomor_pesanan),
        "arti": arti,
        "alasan": alasan.map(kutip),
    }))
}

async fn minta(tx: &mut PgConnection, ruang: &Ruang, daftar: &[Value]) -> Result<Value, Galat> {
    let (mut tanya, mut rincian) = (Vec::new(), Vec::new());
    for satu in daftar {
        let mut h = bukti(tx, ruang, satu).await?;
        if h.get("galat").is_some() {
            h["kasus_id"] = satu["kasus_id"].clone();
            rincian.push(h);
        } else {
            tanya.push(h["teks"].as_str().unwrap_or("").to_string());
        }
    }
    if tanya.is_empty() {
        let h = rincian.first().cloned().unwrap_or_else(salah);
        return Ok(
            json!({ "galat": h["galat"], "saran": h["saran"], "teks": h["teks"],
                          "rincian": rincian }),
        );
    }
    Ok(json!({ "teks": tanya.join(" "), "rincian": rincian }))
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
