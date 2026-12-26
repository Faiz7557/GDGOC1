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
}

impl Tujuan {
    pub fn nama(self) -> &'static str {
        match self {
            Tujuan::Baca => "baca",
            Tujuan::BacaGambar => "baca_gambar",
            Tujuan::Selidik => "selidik",
        }
    }

    pub fn effort(self) -> &'static str {
        match self {
            Tujuan::Selidik => "medium",
            _ => "low",
        }
    }

    pub fn maks_keluaran(self) -> u32 {
        match self {
            Tujuan::Baca => 1_500,
            Tujuan::BacaGambar => 2_000,
            Tujuan::Selidik => 2_500,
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

/// Balasan yang disiapkan untuk uji, dipakai berurutan.
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Default)]
pub struct Rekaman(std::sync::Arc<std::sync::Mutex<Pita>>);

#[cfg(debug_assertions)]
#[derive(Debug, Default)]
struct Pita {
    balasan: std::collections::VecDeque<Keluaran>,
    diterima: Vec<Vec<Value>>,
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
        pita.diterima.push(m.item.clone());
        pita.balasan
            .pop_front()
            .ok_or(GalatOtak::Jawaban("rekaman habis"))
    }
}
