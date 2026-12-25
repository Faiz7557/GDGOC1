use crate::uang::{Rupiah, UangSalah};
use calamine::{DataRef, ExcelDateTime, ExcelDateTimeType, Reader, Xlsx};
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Cursor;

const MAKS_BERKAS: usize = 4 * 1024 * 1024;
const MAKS_DIBUKA: u64 = 100 * 1024 * 1024;
const MAKS_SHEET: usize = 30;
const MAKS_PESANAN: usize = 2000;
// Teks bersama bisa dirujuk berulang kali, jadi jumlah sel dan panjangnya dibatasi sendiri.
const MAKS_SEL: usize = 500_000;
const MAKS_TEKS: usize = 300;
const MAKS_PERINGATAN: usize = 200;
const BARIS_JUDUL: u32 = 20;

const NO_PESANAN: &str = "No. Pesanan";
const TOTAL: &str = "Total Penghasilan";
/// Akhiran `*` berarti awalan.
const KOLOM_RUPIAH: &[&str] = &[
    TOTAL,
    "Harga Produk",
    "Jumlah Pengembalian Dana ke Pembeli",
    "Kompensasi",
    "Ongkir Dibayar Pembeli",
    "Ongkos Kirim yang Dibayarkan ke Jasa Kirim",
    "Potongan Ongkos Kirim dari Jasa Kirim",
    "Gratis Ongkir dari Shopee",
    "Ongkos Kirim Pengembalian Barang",
    "Return to Seller Fee",
    "Pengembalian Biaya Kirim",
    "Voucher disponsor oleh Penjual",
    "Cashback Koin disponsori Penjual",
    "Diskon Produk dari Shopee",
    "Voucher co-fund disponsor oleh Penjual",
    "Cashback Koin Co-fund disponsori Penjual",
    "Biaya Administrasi",
    "Biaya Proses Pesanan",
    "Biaya Gratis Ongkir XTRA*",
    "Biaya Layanan*",
    "Payment Method Surcharge (AMP)",
    "AMP Deduction",
    "AMS Service Fee",
    "Biaya Kampanye",
    "Biaya Komisi AMS",
    "Biaya Isi Saldo Otomatis (dari Penghasilan)",
    "Premi",
    "Biaya Transaksi",
    "FBS Fee",
    "PPh 22",
];

#[derive(Debug)]
pub enum Laporan {
    Penghasilan(Penghasilan),
    Pesanan(Vec<BarisPesanan>, Vec<Peringatan>),
}
#[derive(Debug)]
pub struct Penghasilan {
    pub dari: Option<NaiveDate>,
    pub sampai: Option<NaiveDate>,
    pub pesanan: Vec<BarisPenghasilan>,
    pub penyesuaian: Vec<BarisPenyesuaian>,
    pub selisih: Vec<BarisSelisih>,
    pub peringatan: Vec<Peringatan>,
}
#[derive(Debug)]
pub struct BarisPenghasilan {
    pub nomor: String,
    pub no_pengajuan: String,
    pub dibuat: Option<NaiveDate>,
    pub dilepas: Option<NaiveDate>,
    pub komponen: Vec<(String, Rupiah)>,
    pub total_cocok: bool,
    pub sheet: String,
    pub baris: u32,
}
#[derive(Debug)]
pub struct BarisPenyesuaian {
    pub tanggal: Option<NaiveDate>,
    pub tipe: String,
    pub alasan: String,
    pub jumlah: Rupiah,
    pub nomor_pesanan: Option<String>,
    pub baris: u32,
}
#[derive(Debug)]
pub struct BarisSelisih {
    pub nomor: String,
    pub estimasi: Rupiah,
    pub aktual: Rupiah,
    pub alasan: String,
    pub baris: u32,
}
#[derive(Debug)]
pub struct BarisPesanan {
    pub nomor: String,
    pub status: Option<String>,
    pub dibuat: Option<NaiveDate>,
}
#[derive(Debug)]
pub struct Peringatan {
    pub kode: &'static str,
    pub pesan: String,
    pub sheet: Option<String>,
    pub baris: Option<u32>,
}
impl From<&Peringatan> for serde_json::Value {
    fn from(p: &Peringatan) -> Self {
        serde_json::json!({ "kode": p.kode, "pesan": p.pesan, "sheet": p.sheet, "baris": p.baris })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum GalatLaporan {
    BukanXlsx,
    TerlaluBesar,
    KolomHilang(&'static str),
}

impl std::fmt::Display for GalatLaporan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BukanXlsx => f.write_str("Berkas ini bukan .xlsx."),
            Self::TerlaluBesar => f.write_str("Berkas terlalu besar."),
            Self::KolomHilang(kolom) => write!(f, "Kolom wajib tidak ditemukan: {kolom}"),
        }
    }
}

#[derive(Default)]
struct Catatan {
    daftar: Vec<Peringatan>,
    terpotong: usize,
}

impl Catatan {
    fn tambah(&mut self, kode: &'static str, pesan: String, sheet: &str, baris: Option<u32>) {
        if self.daftar.len() < MAKS_PERINGATAN {
            let sheet = Some(sheet.to_string());
            self.daftar.push(Peringatan {
                kode,
                pesan,
                sheet,
                baris,
            });
        } else {
            self.terpotong += 1;
        }
    }

    fn selesai(mut self) -> Vec<Peringatan> {
        if self.terpotong > 0 {
            self.daftar.push(Peringatan {
                kode: "peringatan_dipotong",
                pesan: format!("{} peringatan lain tidak ditampilkan.", self.terpotong),
                sheet: None,
                baris: None,
            });
        }
        self.daftar
    }
}

enum Sel {
    Teks(String),
    Angka(f64),
    Tanggal(Option<NaiveDate>),
}

/// Nomor baris dan kolom mulai dari 0.
type Baris = BTreeMap<u32, BTreeMap<u32, Sel>>;

struct Lembar {
    nama: String,
    baris: Baris,
}

struct Judul {
    baris: u32,
    kolom: Vec<(u32, String)>,
}

impl Judul {
    fn cari_kolom(&self, cocok: impl Fn(&str) -> bool) -> Option<u32> {
        self.kolom
            .iter()
            .find(|k| cocok(&rapikan(&k.1)))
            .map(|k| k.0)
    }

    fn kolom(&self, nama: &str) -> Option<u32> {
        let nama = rapikan(nama);
        self.cari_kolom(|k| k == nama)
    }

    fn awalan(&self, awalan: &str) -> Option<u32> {
        let awalan = rapikan(awalan);
        self.cari_kolom(|k| k.starts_with(&awalan))
    }
}

fn rapikan(teks: &str) -> String {
    let kata: Vec<_> = teks.split_whitespace().collect();
    kata.join(" ").to_lowercase()
}

fn potong(teks: &str, n: usize) -> String {
    teks.trim().chars().take(n).collect()
}

fn cari_judul(lembar: &Lembar, cocok: impl Fn(&Judul) -> bool) -> Option<Judul> {
    lembar
        .baris
        .range(..BARIS_JUDUL)
        .map(|(&baris, isi)| Judul {
            baris,
            kolom: isi
                .iter()
                .filter_map(|(&c, sel)| match sel {
                    Sel::Teks(t) => Some((
                        c,
                        potong(t, 80)
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" "),
                    )),
                    _ => None,
                })
                .collect(),
        })
        .find(|j| cocok(j))
}

fn teks(isi: &BTreeMap<u32, Sel>, kolom: Option<u32>, n: usize) -> String {
    match kolom.and_then(|c| isi.get(&c)) {
        Some(Sel::Teks(t)) => potong(t, n),
        Some(Sel::Angka(a)) => a.to_string(),
        _ => String::new(),
    }
}

fn uang(isi: &BTreeMap<u32, Sel>, kolom: u32) -> Result<Rupiah, UangSalah> {
    match isi.get(&kolom) {
        None => Ok(Rupiah(0)),
        Some(Sel::Teks(t)) => Rupiah::baca(t),
        Some(Sel::Angka(a)) => Rupiah::dari_sel(*a),
        Some(Sel::Tanggal(_)) => Err(UangSalah),
    }
}

/// Isi sel tidak pernah masuk ke pesan: bisa saja itu data pembeli yang salah tempat.
fn baca_uang(
    isi: &BTreeMap<u32, Sel>,
    kolom: u32,
    nama: &str,
    sheet: &str,
    baris: u32,
    catatan: &mut Catatan,
) -> Option<Rupiah> {
    let hasil = uang(isi, kolom).ok();
    if hasil.is_none() {
        let pesan = format!("Angka di kolom \"{nama}\" tidak terbaca.");
        catatan.tambah("angka_salah", pesan, sheet, Some(baris));
    }
    hasil
}

fn dari_serial(serial: f64) -> Option<NaiveDate> {
    if !(1.0..2_958_466.0).contains(&serial) {
        return None;
    }
    dari_excel(ExcelDateTime::new(
        serial,
        ExcelDateTimeType::DateTime,
        false,
    ))
}

fn dari_excel(d: ExcelDateTime) -> Option<NaiveDate> {
    let (tahun, bulan, hari, ..) = d.to_ymd_hms_milli();
    NaiveDate::from_ymd_opt(tahun.into(), bulan.into(), hari.into())
}

/// `Ok(None)` berarti kosong.
fn tanggal(sel: Option<&Sel>) -> Result<Option<NaiveDate>, ()> {
    let hasil = match sel {
        None => return Ok(None),
        Some(Sel::Tanggal(t)) => *t,
        Some(Sel::Angka(a)) => dari_serial(*a),
        Some(Sel::Teks(t)) if matches!(t.trim(), "" | "-") => return Ok(None),
        Some(Sel::Teks(t)) => {
            let awal = t.trim().split([' ', 'T']).next().unwrap_or_default();
            NaiveDate::parse_from_str(awal, "%Y-%m-%d").ok()
        }
    };
    hasil.map(Some).ok_or(())
}

fn baca_tanggal(
    isi: &BTreeMap<u32, Sel>,
    kolom: Option<u32>,
    sheet: &str,
    baris: u32,
    catatan: &mut Catatan,
) -> Option<NaiveDate> {
    tanggal(kolom.and_then(|c| isi.get(&c))).unwrap_or_else(|()| {
        let pesan = "Tanggal tidak terbaca.".to_string();
        catatan.tambah("tanggal_salah", pesan, sheet, Some(baris));
        None
    })
}

/// `Err` berisi kode peringatan.
fn nomor(sel: Option<&Sel>) -> Result<Option<String>, &'static str> {
    // Mulai 2^53, f64 tidak lagi membedakan bilangan bulat yang berdekatan.
    const BATAS: f64 = (1u64 << 53) as f64;
    let teks = match sel {
        None => return Ok(None),
        Some(Sel::Angka(a)) if a.fract() == 0.0 && a.abs() < BATAS => (*a as i64).to_string(),
        Some(Sel::Angka(a)) if a.abs() >= BATAS => return Err("nomor_tidak_utuh"),
        Some(Sel::Teks(t)) if matches!(t.trim(), "" | "-") => return Ok(None),
        Some(Sel::Teks(t)) => t.trim().to_string(),
        Some(_) => return Err("nomor_tidak_sah"),
    };
    // Sama dengan CHECK pesanan.nomor di database.
    let sah = (4..=40).contains(&teks.len())
        && teks.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if sah {
        Ok(Some(teks))
    } else {
        Err("nomor_tidak_sah")
    }
}

fn tolak_nomor(kode: &'static str, sheet: &str, baris: u32, catatan: &mut Catatan) {
    let pesan = "Nomor pesanan tidak sah, baris dilewati.".to_string();
    catatan.tambah(kode, pesan, sheet, Some(baris));
}

/// Cukup memeriksa direktori: zip >= 9.10, yang juga dipakai calamine, menggagalkan pembacaan
/// begitu isi melebihi ukuran yang diakui. Ukuran palsu karena itu tidak bisa membengkakkan memori.
fn periksa_ukuran(isi: &[u8]) -> Result<(), GalatLaporan> {
    let rusak = |_| GalatLaporan::BukanXlsx;
    let mut zip = zip::ZipArchive::new(Cursor::new(isi)).map_err(rusak)?;
    let mut mengaku = 0u64;
    for i in 0..zip.len() {
        mengaku = mengaku.saturating_add(zip.by_index_raw(i).map_err(rusak)?.size());
    }
    if mengaku > MAKS_DIBUKA {
        return Err(GalatLaporan::TerlaluBesar);
    }
    Ok(())
}

/// Dibaca sel demi sel: `worksheet_range` mengalokasikan seluruh persegi, termasuk sel kosong.
fn baca_lembar(isi: &[u8]) -> Result<Vec<Lembar>, GalatLaporan> {
    let rusak = |_| GalatLaporan::BukanXlsx;
    let mut buku = Xlsx::new(Cursor::new(isi)).map_err(rusak)?;
    let nama = buku.sheet_names();
    if nama.len() > MAKS_SHEET {
        return Err(GalatLaporan::TerlaluBesar);
    }
    let mut jumlah = 0;
    let mut hasil = Vec::new();
    for nama in nama {
        let mut baris = Baris::new();
        let mut pembaca = buku.worksheet_cells_reader(&nama).map_err(rusak)?;
        while let Some(sel) = pembaca.next_cell().map_err(rusak)? {
            let (r, c) = sel.get_position();
            let nilai = match sel.get_value() {
                DataRef::Empty => continue,
                DataRef::String(t) | DataRef::DateTimeIso(t) | DataRef::DurationIso(t) => {
                    Sel::Teks(potong(t, MAKS_TEKS))
                }
                DataRef::SharedString(t) => Sel::Teks(potong(t, MAKS_TEKS)),
                DataRef::Float(a) => Sel::Angka(*a),
                DataRef::Int(a) => Sel::Angka(*a as f64),
                DataRef::DateTime(d) => Sel::Tanggal(dari_excel(*d)),
                DataRef::Bool(b) => Sel::Teks(b.to_string()),
                DataRef::Error(_) => Sel::Teks("#GALAT".into()),
            };
            jumlah += 1;
            if jumlah > MAKS_SEL {
                return Err(GalatLaporan::TerlaluBesar);
            }
            baris.entry(r).or_default().insert(c, nilai);
        }
        hasil.push(Lembar {
            nama: potong(&nama, 40),
            baris,
        });
    }
    Ok(hasil)
}

pub fn urai(isi: &[u8]) -> Result<Laporan, GalatLaporan> {
    if isi.len() > MAKS_BERKAS {
        return Err(GalatLaporan::TerlaluBesar);
    }
    periksa_ukuran(isi)?;
    let lembar = baca_lembar(isi)?;
    let penghasilan: Vec<&Lembar> = lembar
        .iter()
        .filter(|l| {
            let nama = rapikan(&l.nama);
            nama == "income" || nama.starts_with("penghasilan")
        })
        .collect();
    if penghasilan.is_empty() {
        urai_pesanan(&lembar)
    } else {
        urai_penghasilan(&lembar, &penghasilan).map(Laporan::Penghasilan)
    }
}

fn urai_pesanan(lembar: &[Lembar]) -> Result<Laporan, GalatLaporan> {
    let mut catatan = Catatan::default();
    let mut hasil: Vec<BarisPesanan> = Vec::new();
    let mut letak = HashMap::new();
    let mut hilang = NO_PESANAN;
    let mut ketemu = false;
    for l in lembar {
        let Some(judul) = cari_judul(l, |j| j.kolom(NO_PESANAN).is_some()) else {
            continue;
        };
        let Some(k_status) = judul.kolom("Status Pesanan") else {
            hilang = "Status Pesanan";
            continue;
        };
        ketemu = true;
        let k_nomor = judul.kolom(NO_PESANAN);
        let k_dibuat = judul.kolom("Waktu Pesanan Dibuat");
        if k_dibuat.is_none() {
            let pesan = "Kolom \"Waktu Pesanan Dibuat\" tidak ada.".to_string();
            catatan.tambah("kolom_hilang", pesan, &l.nama, None);
        }
        for (&r, isi) in l.baris.range(judul.baris + 1..) {
            let baris = r + 1;
            let nomor = match nomor(k_nomor.and_then(|c| isi.get(&c))) {
                Ok(Some(n)) => n,
                Ok(None) => {
                    if !teks(isi, Some(k_status), 100).is_empty() {
                        tolak_nomor("nomor_kosong", &l.nama, baris, &mut catatan);
                    }
                    continue;
                }
                Err(kode) => {
                    tolak_nomor(kode, &l.nama, baris, &mut catatan);
                    continue;
                }
            };
            // Ekspor berisi satu baris per produk; status dan waktunya sama.
            if letak.contains_key(&nomor) {
                continue;
            }
            if hasil.len() == MAKS_PESANAN {
                return Err(GalatLaporan::TerlaluBesar);
            }
            let status = Some(teks(isi, Some(k_status), 100)).filter(|s| !s.is_empty());
            let dibuat = baca_tanggal(isi, k_dibuat, &l.nama, baris, &mut catatan);
            letak.insert(nomor.clone(), hasil.len());
            hasil.push(BarisPesanan {
                nomor,
                status,
                dibuat,
            });
        }
    }
    if !ketemu {
        return Err(GalatLaporan::KolomHilang(hilang));
    }
    Ok(Laporan::Pesanan(hasil, catatan.selesai()))
}

struct BarisMentah {
    baris: u32,
    dibuat: Option<NaiveDate>,
    komponen: Vec<(String, Rupiah)>,
    rusak: bool,
}

struct Kelompok {
    nomor: String,
    no_pengajuan: String,
    dilepas: Option<NaiveDate>,
    sheet: String,
    isi: Vec<BarisMentah>,
}

fn jumlahkan<'a>(deret: impl Iterator<Item = &'a BarisMentah>) -> Vec<(String, Rupiah)> {
    let mut hasil: Vec<(String, Rupiah)> = Vec::new();
    for (nama, n) in deret.flat_map(|b| &b.komponen) {
        match hasil.iter_mut().find(|h| h.0 == *nama) {
            Some(h) => h.1 = h.1 + *n,
            None => hasil.push((nama.clone(), *n)),
        }
    }
    hasil
}

/// TRD 7 butir 6: baris pertama adalah ringkasan bila sama dengan jumlah baris sesudahnya.
/// Kolom yang tidak diisi di baris rincian diabaikan.
fn pertama_ringkasan(isi: &[BarisMentah]) -> bool {
    let Some((pertama, lain)) = isi.split_first() else {
        return false;
    };
    let rincian = jumlahkan(lain.iter());
    let mut ada = false;
    rincian.iter().filter(|r| r.1 != Rupiah(0)).all(|r| {
        ada = true;
        pertama.komponen.contains(r)
    }) && ada
}

fn kelompokkan(
    l: &Lembar,
    judul: &Judul,
    letak: &mut HashMap<(String, String, Option<NaiveDate>), usize>,
    hasil: &mut Vec<Kelompok>,
    catatan: &mut Catatan,
) -> Result<(), GalatLaporan> {
    let k_nomor = judul.kolom(NO_PESANAN);
    let k_pengajuan = judul.kolom("No. Pengajuan");
    let k_dibuat = judul.kolom("Waktu Pesanan Dibuat");
    let k_dilepas = judul.kolom("Tanggal Dana Dilepaskan");
    if judul.kolom(TOTAL).is_none() {
        return Err(GalatLaporan::KolomHilang(TOTAL));
    }

    let mut rupiah: Vec<(u32, String)> = Vec::new();
    let mut lain: Vec<(u32, &str)> = Vec::new();
    for (c, nama) in &judul.kolom {
        let kecil = rapikan(nama);
        let dikenal = KOLOM_RUPIAH.iter().find(|k| match k.strip_suffix('*') {
            Some(awalan) => kecil.starts_with(&rapikan(awalan)),
            None => kecil == rapikan(k),
        });
        match dikenal {
            Some(k) if k.ends_with('*') => rupiah.push((*c, nama.clone())),
            Some(k) => rupiah.push((*c, k.to_string())),
            None if [k_nomor, k_pengajuan, k_dibuat, k_dilepas].contains(&Some(*c)) => {}
            None if kecil != "no." => lain.push((*c, nama)),
            None => {}
        }
    }

    // Nama kolom jenis baris tidak diketahui, jadi dikenali dari isinya.
    let data = || l.baris.range(judul.baris + 1..);
    let nilai = |isi: &BTreeMap<u32, Sel>, c: u32| rapikan(&teks(isi, Some(c), 10));
    let k_jenis = judul.kolom.iter().map(|k| k.0).find(|&c| {
        data().any(|(_, isi)| nilai(isi, c) == "sku")
            && data().any(|(_, isi)| matches!(nilai(isi, c).as_str(), "order" | "pesanan"))
    });

    let mut hanya_sku = Vec::new();
    for (&r, isi) in data() {
        let baris = r + 1;
        let nomor = nomor(k_nomor.and_then(|c| isi.get(&c)));
        if k_jenis.is_some_and(|c| nilai(isi, c) == "sku") {
            if let Ok(Some(n)) = nomor {
                hanya_sku.push((n, baris));
            }
            continue;
        }
        let nomor = match nomor {
            Ok(Some(n)) => n,
            Ok(None) => {
                if rupiah.iter().any(|(c, _)| uang(isi, *c) != Ok(Rupiah(0))) {
                    tolak_nomor("nomor_kosong", &l.nama, baris, catatan);
                }
                continue;
            }
            Err(kode) => {
                tolak_nomor(kode, &l.nama, baris, catatan);
                continue;
            }
        };

        // Hanya peringatan; bila kolom asing itu memang uang, pencocokan total yang menandainya.
        lain.retain(|&(c, nama)| {
            let berangka = match isi.get(&c) {
                // Awalan nol berarti telepon atau kode, bukan uang.
                Some(Sel::Teks(t)) if t.trim().starts_with('0') => false,
                Some(Sel::Teks(_) | Sel::Angka(_)) => uang(isi, c).is_ok_and(|n| n != Rupiah(0)),
                _ => false,
            };
            if berangka {
                let pesan = format!("Kolom \"{nama}\" berisi angka tetapi tidak dikenal.");
                catatan.tambah("kolom_tidak_dikenal", pesan, &l.nama, Some(baris));
            }
            !berangka
        });

        let mut rusak = false;
        let mut komponen = Vec::new();
        for (c, nama) in &rupiah {
            match baca_uang(isi, *c, nama, &l.nama, baris, catatan) {
                Some(Rupiah(0)) => {}
                Some(n) => komponen.push((nama.clone(), n)),
                None => rusak = true,
            }
        }
        let dibuat = baca_tanggal(isi, k_dibuat, &l.nama, baris, catatan);
        let dilepas = baca_tanggal(isi, k_dilepas, &l.nama, baris, catatan);
        let no_pengajuan = teks(isi, k_pengajuan, 100);

        let kunci = (nomor.clone(), no_pengajuan.clone(), dilepas);
        let i = *letak.entry(kunci).or_insert_with(|| {
            hasil.push(Kelompok {
                nomor,
                no_pengajuan,
                dilepas,
                sheet: l.nama.clone(),
                isi: Vec::new(),
            });
            hasil.len() - 1
        });
        hasil[i].isi.push(BarisMentah {
            baris,
            dibuat,
            komponen,
            rusak,
        });
    }

    if !hanya_sku.is_empty() {
        let ada: HashSet<&str> = hasil.iter().map(|k| k.nomor.as_str()).collect();
        for (n, baris) in hanya_sku {
            if !ada.contains(n.as_str()) {
                let pesan = "Hanya ada baris produk tanpa baris pesanan, dilewati.".to_string();
                catatan.tambah("hanya_baris_sku", pesan, &l.nama, Some(baris));
            }
        }
    }
    Ok(())
}

fn urai_penghasilan(
    lembar: &[Lembar],
    penghasilan: &[&Lembar],
) -> Result<Penghasilan, GalatLaporan> {
    let mut catatan = Catatan::default();
    let (mut letak, mut kelompok) = (HashMap::new(), Vec::new());
    let mut ketemu = false;
    for l in penghasilan {
        match cari_judul(l, |j| j.kolom(NO_PESANAN).is_some()) {
            Some(judul) => {
                ketemu = true;
                kelompokkan(l, &judul, &mut letak, &mut kelompok, &mut catatan)?;
            }
            None if l.baris.is_empty() => {}
            None => {
                let pesan = format!("Baris judul \"{NO_PESANAN}\" tidak ditemukan.");
                catatan.tambah("sheet_tidak_terbaca", pesan, &l.nama, None);
            }
        }
    }
    if !ketemu {
        return Err(GalatLaporan::KolomHilang(NO_PESANAN));
    }
    let unik: HashSet<&str> = kelompok.iter().map(|k| k.nomor.as_str()).collect();
    if unik.len() > MAKS_PESANAN {
        return Err(GalatLaporan::TerlaluBesar);
    }

    let mut bermasalah = HashSet::new();
    let (mut dari, mut sampai) = (None, None);
    let mut penyesuaian = Vec::new();
    let mut selisih = Vec::new();
    for l in lembar {
        match rapikan(&l.nama).as_str() {
            "summary" => (dari, sampai) = urai_periode(l, &mut catatan),
            "adjustment" => {
                urai_penyesuaian(l, &mut penyesuaian, &mut bermasalah, &mut catatan);
            }
            "shipping fee discrepancy" => {
                urai_selisih(l, &mut selisih, &mut bermasalah, &mut catatan);
            }
            _ => {}
        }
    }

    let pesanan = kelompok
        .into_iter()
        .map(|k| {
            let ringkas = pertama_ringkasan(&k.isi);
            if ringkas {
                let pesan = "Baris rincian produk tidak dijumlahkan lagi.".to_string();
                catatan.tambah(
                    "baris_rincian_dilewati",
                    pesan,
                    &k.sheet,
                    Some(k.isi[1].baris),
                );
            }
            let komponen = jumlahkan(k.isi.iter().take(if ringkas { 1 } else { k.isi.len() }));
            let (mut total, mut rincian) = (Rupiah(0), Rupiah(0));
            for (nama, n) in &komponen {
                match nama.as_str() {
                    TOTAL => total = *n,
                    "Kompensasi" => {}
                    _ => rincian = rincian + *n,
                }
            }
            let total_cocok = (total - rincian).0.abs() <= 1
                && !k.isi.iter().any(|b| b.rusak)
                && !bermasalah.contains(&k.nomor);
            BarisPenghasilan {
                total_cocok,
                komponen,
                dibuat: k.isi.iter().find_map(|b| b.dibuat),
                baris: k.isi[0].baris,
                nomor: k.nomor,
                no_pengajuan: k.no_pengajuan,
                dilepas: k.dilepas,
                sheet: k.sheet,
            }
        })
        .collect();

    Ok(Penghasilan {
        dari,
        sampai,
        pesanan,
        penyesuaian,
        selisih,
        peringatan: catatan.selesai(),
    })
}

fn urai_periode(l: &Lembar, catatan: &mut Catatan) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let cari = |label: &str| {
        let isi = l
            .baris
            .values()
            .find(|isi| rapikan(&teks(isi, Some(0), 20)).trim_end_matches(':') == label)?;
        tanggal(isi.range(1..).next().map(|s| s.1)).ok().flatten()
    };
    let (dari, sampai) = (cari("dari"), cari("ke"));
    match (dari, sampai) {
        (Some(d), Some(s)) if d <= s => (dari, sampai),
        _ => {
            let pesan = "Periode laporan tidak terbaca.".to_string();
            catatan.tambah("periode_tidak_terbaca", pesan, &l.nama, None);
            (None, None)
        }
    }
}

fn urai_penyesuaian(
    l: &Lembar,
    hasil: &mut Vec<BarisPenyesuaian>,
    bermasalah: &mut HashSet<String>,
    catatan: &mut Catatan,
) {
    const TIPE: &str = "Tipe Penyesuaian";
    const JUMLAH: &str = "Biaya Penyesuaian";
    let judul = cari_judul(l, |j| {
        j.kolom.first().is_some_and(|k| rapikan(&k.1) == "no.") && j.kolom(TIPE).is_some()
    });
    let Some((judul, k_jumlah)) = judul.and_then(|j| j.kolom(JUMLAH).map(|c| (j, c))) else {
        if !l.baris.is_empty() {
            let pesan = format!("Kolom \"{TIPE}\" atau \"{JUMLAH}\" tidak ditemukan.");
            catatan.tambah("sheet_tidak_terbaca", pesan, &l.nama, None);
        }
        return;
    };
    let k_nomor = judul.kolom(NO_PESANAN);
    for (&r, isi) in l.baris.range(judul.baris + 1..) {
        let baris = r + 1;
        let jumlah_baris = isi.values().any(
            |s| matches!(s, Sel::Teks(t) if rapikan(t).trim_end_matches(':') == "total biaya"),
        );
        if jumlah_baris {
            continue;
        }
        let nomor = nomor(k_nomor.and_then(|c| isi.get(&c)));
        let Some(jumlah) = baca_uang(isi, k_jumlah, JUMLAH, &l.nama, baris, catatan) else {
            bermasalah.extend(nomor.ok().flatten());
            continue;
        };
        if jumlah == Rupiah(0) {
            continue;
        }
        let nomor_pesanan = match nomor {
            Ok(n) => n,
            Err(kode) => {
                tolak_nomor(kode, &l.nama, baris, catatan);
                continue;
            }
        };
        let tipe = teks(isi, judul.kolom(TIPE), 100);
        if tipe.is_empty() {
            let pesan = format!("Baris tanpa \"{TIPE}\" dilewati.");
            catatan.tambah("tipe_kosong", pesan, &l.nama, Some(baris));
            continue;
        }
        let k_tanggal = judul.kolom("Tanggal Penyesuaian");
        hasil.push(BarisPenyesuaian {
            tanggal: baca_tanggal(isi, k_tanggal, &l.nama, baris, catatan),
            tipe,
            alasan: teks(isi, judul.kolom("Alasan"), MAKS_TEKS),
            jumlah,
            nomor_pesanan,
            baris,
        });
    }
}

fn urai_selisih(
    l: &Lembar,
    hasil: &mut Vec<BarisSelisih>,
    bermasalah: &mut HashSet<String>,
    catatan: &mut Catatan,
) {
    const ESTIMASI: &str = "Estimasi Ongkos Kirim";
    const AKTUAL: &str = "Ongkos Kirim yang Dibayarkan";
    let judul = cari_judul(l, |j| j.kolom(NO_PESANAN).is_some());
    let kolom = judul.and_then(|j| {
        let (e, a) = (j.awalan(ESTIMASI)?, j.awalan(AKTUAL)?);
        Some((j, e, a))
    });
    let Some((judul, k_estimasi, k_aktual)) = kolom else {
        if !l.baris.is_empty() {
            let pesan = format!("Kolom \"{ESTIMASI}\" atau \"{AKTUAL}\" tidak ditemukan.");
            catatan.tambah("sheet_tidak_terbaca", pesan, &l.nama, None);
        }
        return;
    };
    let k_nomor = judul.kolom(NO_PESANAN);
    let mut sudah = HashSet::new();
    for (&r, isi) in l.baris.range(judul.baris + 1..) {
        let baris = r + 1;
        let nomor = nomor(k_nomor.and_then(|c| isi.get(&c)));
        let estimasi = baca_uang(isi, k_estimasi, ESTIMASI, &l.nama, baris, catatan);
        let aktual = baca_uang(isi, k_aktual, AKTUAL, &l.nama, baris, catatan);
        let nomor = match nomor {
            Ok(Some(n)) => n,
            Ok(None) => {
                if (estimasi, aktual) != (Some(Rupiah(0)), Some(Rupiah(0))) {
                    tolak_nomor("nomor_kosong", &l.nama, baris, catatan);
                }
                continue;
            }
            Err(kode) => {
                tolak_nomor(kode, &l.nama, baris, catatan);
                continue;
            }
        };
        let (Some(estimasi), Some(aktual)) = (estimasi, aktual) else {
            bermasalah.insert(nomor);
            continue;
        };
        if !sudah.insert(nomor.clone()) {
            let pesan = "Pesanan ini muncul dua kali; hanya baris pertama dipakai.".to_string();
            catatan.tambah("baris_ganda", pesan, &l.nama, Some(baris));
            continue;
        }
        hasil.push(BarisSelisih {
            nomor,
            // Potongan ditulis negatif di sebagian laporan; database menyimpan besarnya.
            estimasi: Rupiah(estimasi.0.abs()),
            aktual: Rupiah(aktual.0.abs()),
            alasan: teks(isi, judul.awalan("Discrepancy reason"), MAKS_TEKS),
            baris,
        });
    }
}
