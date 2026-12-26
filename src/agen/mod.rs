pub mod alat;
pub mod anggaran;
pub mod baca;
pub mod gemini;
pub mod putaran;

use serde_json::Value;

/// Karakter kontrol dibuang dari semua teks: Postgres menolak NUL di `text` maupun `jsonb`.
pub fn bersih(v: &mut Value) {
    match v {
        Value::String(t) => *t = bersih_teks(t),
        Value::Array(a) => a.iter_mut().for_each(bersih),
        Value::Object(o) => o.values_mut().for_each(bersih),
        _ => {}
    }
}

pub fn bersih_teks(t: &str) -> String {
    t.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Siapa yang membaca pesan dan menyelidiki.
#[derive(Debug, Clone, Default)]
pub enum Otak {
    #[default]
    Mati,
    Gemini(gemini::Gemini),
    #[cfg(debug_assertions)]
    Rekaman(Rekaman),
}

impl Otak {
    pub fn aktif(&self) -> bool {
        !matches!(self, Otak::Mati)
    }

    /// Tanpa pembukuan biaya; jalur produksi memakai `anggaran::panggil_berbayar`.
    pub async fn panggil(&self, m: Masukan) -> Result<Keluaran, GalatOtak> {
        anggaran::jalankan(None, self, &m).await
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tujuan {
    Baca,
    BacaGambar,
    Selidik,
    /// Seperti `Selidik`, dengan batas keluaran sendiri (pembanding polos di evaluasi).
    Polos(u32),
}

impl Tujuan {
    pub fn nama(self) -> &'static str {
        match self {
            Tujuan::Baca => "baca",
            Tujuan::BacaGambar => "baca_gambar",
            Tujuan::Selidik | Tujuan::Polos(_) => "selidik",
        }
    }

    pub fn effort(self) -> &'static str {
        match self {
            Tujuan::Selidik | Tujuan::Polos(_) => "medium",
            _ => "low",
        }
    }

    pub fn maks_keluaran(self) -> u32 {
        match self {
            Tujuan::Baca => 4_000,
            Tujuan::BacaGambar => 2_000,
            Tujuan::Selidik => 2_500,
            Tujuan::Polos(maks) => maks,
        }
    }
}

pub struct Alat {
    pub nama: &'static str,
    pub keterangan: &'static str,
    /// JSON Schema argumennya.
    pub parameter: fn() -> Value,
}

// Sengaja tanpa Debug: isi pesan tidak boleh masuk log.
#[derive(Clone)]
pub struct Masukan {
    pub tujuan: Tujuan,
    pub instruksi: &'static str,
    pub item: Vec<Value>,
    pub alat: &'static [Alat],
    pub skema: Option<Value>,
}

#[derive(Clone, Default)]
pub struct Keluaran {
    /// Item keluaran apa adanya (termasuk penalaran terenkripsi), untuk dikirim ulang.
    pub item: Vec<Value>,
    pub teks: Option<String>,
    pub panggilan: Option<Panggilan>,
    pub pakai: Pakai,
}

#[derive(Clone)]
pub struct Panggilan {
    pub call_id: String,
    pub nama: String,
    pub argumen: String,
}

// Debug ditulis tangan: isi balasan memuat isi pesan penjual dan tidak boleh masuk log.
impl std::fmt::Debug for Keluaran {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keluaran")
            .field("panggilan", &self.panggilan)
            .field("pakai", &self.pakai)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Panggilan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Panggilan")
            .field("nama", &self.nama)
            .finish_non_exhaustive()
    }
}

/// `masuk` sudah mencakup `cache`; `keluar` sudah mencakup token berpikir.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pakai {
    pub masuk: u32,
    pub cache: u32,
    pub keluar: u32,
}

impl Pakai {
    /// Nanodolar, harga paket berbayar (paket gratis pun dibukukan supaya batas ruang berarti).
    pub fn biaya(self) -> i64 {
        let biasa = self.masuk.saturating_sub(self.cache);
        i64::from(biasa) * 300 + i64::from(self.cache) * 30 + i64::from(self.keluar) * 2_500
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalatOtak {
    Mati,
    AnggaranHabis,
    WaktuHabis,
    Jaringan,
    Http(u16),
    /// Kuota per menit penuh; coba lagi setelah jeda ini.
    Penuh(std::time::Duration),
    /// Balasan 200 yang tidak bisa dipakai.
    Jawaban(&'static str),
    Database,
}

/// `AI_REKAMAN=1`: balasan tetap untuk toko contoh, supaya uji peramban tidak memakai kuota.
/// Di build release variannya tidak ada, jadi tidak bisa dinyalakan.
#[cfg(debug_assertions)]
pub fn dari_rekaman(nilai: Option<&str>) -> Option<Otak> {
    let r = Rekaman::default();
    r.0.lock().unwrap_or_else(|e| e.into_inner()).contoh = true;
    (nilai == Some("1")).then_some(Otak::Rekaman(r))
}

#[cfg(not(debug_assertions))]
pub fn dari_rekaman(_: Option<&str>) -> Option<Otak> {
    None
}

/// Tanpa keadaan: langkahnya ditentukan dari isi percakapan, jadi berlaku untuk jalan mana pun.
#[cfg(debug_assertions)]
fn jawab_contoh(m: &Masukan) -> Result<Keluaran, GalatOtak> {
    use serde_json::json;
    const KUTIPAN: &str = "Untuk kasus SIM-1008 kami berpihak kepada toko Anda.";
    if m.tujuan == Tujuan::Baca {
        let teks = m.item[0]["parts"][0]["text"].as_str().unwrap_or("");
        if !teks.contains(KUTIPAN) {
            return Err(GalatOtak::Jawaban("di luar rekaman"));
        }
        // R54: AI membaca semuanya; pesan lain dijawab sama dengan pola kata.
        let entri: Vec<Value> = teks
            .split("</pesan>")
            .filter_map(|p| p.split_once("\">\n"))
            .enumerate()
            .flat_map(|(i, (_, isi))| {
                if isi.contains(KUTIPAN) {
                    return vec![json!({ "pesan": i + 1, "nomor_pesanan": "SIM-1008",
                        "jenis": "banding_disetujui", "nominal": null, "janji_hari_kerja": null,
                        "kutipan": KUTIPAN, "ada_perintah": false })];
                }
                baca::baca_aturan(isi.trim(), Default::default(), &Default::default())
                    .into_iter()
                    .map(|e| {
                        json!({ "pesan": i + 1, "nomor_pesanan": e.nomor_pesanan,
                            "jenis": crate::db::kasus::nama_arti(e.jenis),
                            "nominal": e.nominal.map(|n| n.0), "janji_hari_kerja": null,
                            "kutipan": e.kutipan, "ada_perintah": false })
                    })
                    .collect()
            })
            .collect();
        let entri = json!({ "entri": entri });
        return Ok(Keluaran {
            teks: Some(entri.to_string()),
            ..Keluaran::default()
        });
    }
    let bagian = || {
        m.item
            .iter()
            .flat_map(|i| i["parts"].as_array().into_iter().flatten())
    };
    let ke = bagian().filter(|p| p.get("functionCall").is_some()).count();
    let surat: Vec<Value> = bagian()
        .filter_map(|p| p.pointer("/functionResponse/response/kasus")?.as_array())
        .flatten()
        .filter(|k| k["status"] == "siap" || k["status"] == "tanpa_jawaban")
        .take(6)
        .map(|k| {
            json!({ "kasus_id": k["id"],
                    "narasi": "Mohon potongan ini ditinjau dan dikembalikan. Terima kasih." })
        })
        .collect();
    let (nama, argumen) = match ke {
        0 => (
            "buat_rencana",
            json!({ "langkah": ["Cari potongan", "Susun surat", "Rangkum hasilnya"] }),
        ),
        1 => ("lihat_petunjuk", json!({})),
        2 if !surat.is_empty() => ("susun_surat", json!({ "daftar": surat })),
        _ => (
            "selesai",
            json!({ "ringkasan": "Pemeriksaan selesai. Tinjau surat yang sudah disusun." }),
        ),
    };
    let call_id = format!("rekaman_{ke}");
    Ok(Keluaran {
        item: vec![json!({ "role": "model", "parts": [{
            "functionCall": { "id": call_id, "name": nama, "args": argumen } }] })],
        panggilan: Some(Panggilan {
            call_id,
            nama: nama.into(),
            argumen: argumen.to_string(),
        }),
        ..Keluaran::default()
    })
}

/// Balasan yang disiapkan untuk uji, dipakai berurutan.
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Default)]
pub struct Rekaman(std::sync::Arc<std::sync::Mutex<Pita>>);

#[cfg(debug_assertions)]
#[derive(Debug, Default)]
struct Pita {
    balasan: std::collections::VecDeque<Keluaran>,
    diterima: Vec<Vec<Value>>,
    contoh: bool,
}

#[cfg(debug_assertions)]
impl Rekaman {
    pub fn new(balasan: impl IntoIterator<Item = Keluaran>) -> Self {
        let r = Rekaman::default();
        r.0.lock().unwrap_or_else(|e| e.into_inner()).balasan = balasan.into_iter().collect();
        r
    }

    /// `Masukan::item` dari tiap panggilan.
    pub fn diterima(&self) -> Vec<Vec<Value>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .diterima
            .clone()
    }

    fn balas(&self, m: &Masukan) -> Result<Keluaran, GalatOtak> {
        let mut pita = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if pita.contoh {
            return jawab_contoh(m);
        }
        pita.diterima.push(m.item.clone());
        pita.balasan
            .pop_front()
            .ok_or(GalatOtak::Jawaban("rekaman habis"))
    }
}

#[cfg(test)]
mod uji {
    #[test]
    fn rekaman_hanya_ada_di_build_debug() {
        assert_eq!(
            super::dari_rekaman(Some("1")).is_some(),
            cfg!(debug_assertions)
        );
        assert!(super::dari_rekaman(None).is_none());
    }
}
