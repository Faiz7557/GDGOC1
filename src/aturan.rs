//! Mesin aturan (TRD bagian 6). Murni: tanpa I/O dan tanpa jam sistem.

use crate::{kalender::tambah_hari_kerja, uang::Rupiah};
use chrono::{NaiveDate, TimeDelta};
use uuid::Uuid;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Jenis {
    BandingMenang,
    PesananGagal,
    KlaimBelumCair,
    PphAgustus,
    SelisihOngkir,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Jalur {
    KeberatanPasal14,
    TagihJanji,
    KlaimOngkir,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Butuh {
    Keputusan,
    ArtiPesan,
    Nominal,
    FotoTimbangan,
    LaporanAgustusSeptember,
    PilihanLewatTenggat,
    CekLaporan,
    BuktiPlatform,
    LaporanPencairan,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Alasan {
    SudahDikembalikan,
    BandingKalah,
    KeputusanDibatalkan,
    PengembalianSebagian,
    PesananBerhasil,
    TidakAdaPotongan,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Putusan {
    Layak {
        nominal: Rupiah,
        jalur: Jalur,
        tenggat: Option<NaiveDate>,
    },
    Tunggu {
        nominal: Rupiah,
        sampai: NaiveDate,
    },
    Tahan {
        nominal: Option<Rupiah>,
        butuh: Butuh,
        tenggat: Option<NaiveDate>,
    },
    Tolak {
        alasan: Alasan,
    },
}

#[derive(Debug)]
pub struct Hasil {
    pub putusan: Putusan,
    pub bukti: Vec<Sumber>,
}

/// Baris database asal sebuah angka atau keputusan, sesuai kolom tabel `bukti`.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Sumber {
    Komponen(i64),
    Penyesuaian(i64),
    Selisih(i64),
    Keputusan(Uuid),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum JenisKeputusan {
    BandingDisetujui,
    BandingDitolak,
    KlaimDisetujui,
    KlaimDitolak,
    KeberatanDisetujui,
    KeberatanDitolak,
    MintaBukti,
    BukanKeputusan,
    TidakJelas,
}

/// Hanya keputusan yang masih aktif.
#[derive(Debug, Clone)]
pub struct Keputusan {
    pub sumber: Sumber,
    pub jenis: JenisKeputusan,
    pub tanggal: NaiveDate,
    pub nominal: Option<Rupiah>,
    pub janji_sampai: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct Angka {
    pub sumber: Sumber,
    /// Nama kolom untuk komponen, tipe untuk penyesuaian.
    pub nama: String,
    pub alasan: String,
    pub jumlah: Rupiah,
    /// Tanggal dana dilepas untuk komponen, tanggal penyesuaian untuk penyesuaian.
    pub tanggal: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct Selisih {
    pub sumber: Sumber,
    pub estimasi: Rupiah,
    pub aktual: Rupiah,
}

/// Jawaban penjual. Nominal tidak di sini: koreksinya menjadi baris `keputusan` baru.
#[derive(Debug, Copy, Clone, Default)]
pub struct Jawaban {
    pub tetap_ajukan: bool,
    pub angka_benar: bool,
    pub belum_masuk: bool,
}

/// Masa uang yang disetujui semestinya terlihat: persetujuan pertama sampai batas janji
/// terjauh (R31, R56).
pub fn periode_cair(jenis: Jenis, d: &DataPesanan) -> Option<(NaiveDate, NaiveDate)> {
    use JenisKeputusan::{BandingDisetujui, BandingDitolak, KlaimDisetujui, KlaimDitolak};
    let klaim = jenis == Jenis::KlaimBelumCair;
    let setuju = || match klaim {
        true => persetujuan(d, KlaimDisetujui, KlaimDitolak),
        false => persetujuan(d, BandingDisetujui, BandingDitolak),
    };
    let dari = setuju().map(|k| k.tanggal).min()?;
    // 14 hari kerja adalah kebijakan aplikasi untuk klaim; banding tanpa janji tidak ditunggu.
    let sampai = setuju()
        .map(|k| {
            k.janji_sampai.unwrap_or_else(|| match klaim {
                true => janji_bawaan(k.tanggal),
                false => k.tanggal,
            })
        })
        .max()?;
    Some((dari, sampai))
}

/// Satu pesanan. Untuk `pph_agustus`, `nomor` kosong dan angkanya milik seluruh toko.
#[derive(Debug, Clone)]
pub struct DataPesanan {
    pub nomor: Option<String>,
    pub status: Option<String>,
    pub dibuat: Option<NaiveDate>,
    pub total_cocok: bool,
    pub komponen: Vec<Angka>,
    pub penyesuaian: Vec<Angka>,
    pub selisih: Option<Selisih>,
    pub keputusan: Vec<Keputusan>,
    pub ada_foto_timbangan: bool,
    /// Selisih ongkirnya sudah pernah dikirimi surat.
    pub sudah_dikirim: bool,
    pub jawaban: Jawaban,
    pub cakupan: Vec<(NaiveDate, NaiveDate)>,
}

/// Urutan memakai kredit (TRD bagian 6).
const URUTAN: [Jenis; 4] = [
    Jenis::KlaimBelumCair,
    Jenis::BandingMenang,
    Jenis::PesananGagal,
    Jenis::SelisihOngkir,
];

const NOL: Rupiah = Rupiah(0);
const ONGKIR_RETUR: [&str; 2] = [
    "Ongkos Kirim Pengembalian Barang",
    "Pengembalian Biaya Kirim",
];
const DANA_KEMBALI: &str = "Jumlah Pengembalian Dana ke Pembeli";
const KOMPENSASI: &str = "Kompensasi";
const PPH: &str = "PPh 22";

fn ymd(tahun: i32, bulan: u32, hari: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(tahun, bulan, hari).expect("tanggal tetap")
}

fn nama_sama(a: &Angka, nama: &str) -> bool {
    a.nama.eq_ignore_ascii_case(nama)
}

fn teks(a: &Angka) -> String {
    format!("{} {}", a.nama, a.alasan).to_lowercase()
}

fn jumlah<'a>(deret: impl Iterator<Item = &'a Angka>) -> Rupiah {
    deret.map(|a| a.jumlah).sum()
}

fn kolom<'a>(d: &'a DataPesanan, nama: &'a str) -> impl Iterator<Item = &'a Angka> {
    d.komponen.iter().filter(move |a| nama_sama(a, nama))
}

fn kredit(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    d.penyesuaian
        .iter()
        .filter(|a| a.jumlah > NOL && !teks(a).contains("pph"))
}

/// Uang yang sudah masuk untuk satu jenis, beserta catatan bila barisnya tidak menyebut jenis itu;
/// yang beralamat kepadanya lebih dulu, lalu yang terbaru.
pub(crate) fn uang_untuk(
    jenis: Jenis,
    d: &DataPesanan,
    hari_ini: NaiveDate,
) -> Vec<(&Angka, Option<&'static str>)> {
    let mut uang: Vec<(&Angka, Option<&'static str>)> = if jenis == Jenis::PphAgustus {
        pengembalian_pph(d).map(|a| (a, None)).collect()
    } else {
        // Kelebihan kredit jenis lain hanya disebut bila jenis ini memang memakainya (R30).
        let (sendiri, tersedia) = bagi(jenis, d, hari_ini);
        let ini = sendiri[URUTAN.iter().position(|&j| j == jenis).unwrap_or(0)];
        let meminjam = nilai(jenis, d, hari_ini, tersedia).1 > ini;
        let lebih = |lain: Jenis| {
            let dipakai = URUTAN.into_iter().zip(sendiri).find(|x| x.0 == lain);
            dipakai.is_some_and(|(_, n)| jumlah(kredit(d).filter(|a| milik(a) == Some(lain))) > n)
        };
        let kompensasi = kolom(d, KOMPENSASI)
            .filter(|a| a.jumlah > NOL && jenis == Jenis::KlaimBelumCair)
            .map(|a| (a, None));
        kredit(d)
            .filter_map(|a| match milik(a) {
                None => Some((a, Some("belum tentu untuk tagihan ini"))),
                Some(j) if j == jenis => Some((a, None)),
                Some(j) => (meminjam && lebih(j))
                    .then_some((a, Some("kelebihan kredit untuk tagihan lain"))),
            })
            .chain(kompensasi)
            .collect()
    };
    uang.sort_by_key(|(a, catatan)| (catatan.is_some(), std::cmp::Reverse(a.tanggal)));
    uang
}

/// Jenis yang jelas disebut teks sebuah kredit (R30).
fn milik(a: &Angka) -> Option<Jenis> {
    let t = teks(a);
    let memuat = |kata: &[&str]| kata.iter().any(|k| t.contains(k));
    let ongkir = memuat(&["ongkir", "ongkos kirim"]);
    if ongkir && memuat(&["retur", "pengembalian"]) {
        Some(Jenis::BandingMenang)
    } else if memuat(&["klaim", "kompensasi", "ganti rugi"]) {
        Some(Jenis::KlaimBelumCair)
    } else if memuat(&[
        "biaya administrasi",
        "biaya layanan",
        "biaya transaksi",
        "biaya proses",
    ]) {
        Some(Jenis::PesananGagal)
    } else if ongkir && memuat(&["selisih"]) {
        Some(Jenis::SelisihOngkir)
    } else {
        None
    }
}

fn komponen_ongkir(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    d.komponen
        .iter()
        .filter(|a| ONGKIR_RETUR.iter().any(|n| nama_sama(a, n)))
}

fn penyesuaian_ongkir(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    d.penyesuaian.iter().filter(|a| {
        let t = teks(a);
        a.jumlah < NOL
            && (t.contains("ongkir") || t.contains("ongkos kirim"))
            && (t.contains("retur") || t.contains("pengembalian"))
    })
}

fn potongan_retur(d: &DataPesanan) -> Rupiah {
    -(jumlah(komponen_ongkir(d)).min(NOL) + jumlah(penyesuaian_ongkir(d)))
}

fn komponen_biaya(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    d.komponen.iter().filter(|a| {
        let n = a.nama.to_lowercase();
        [
            "biaya administrasi",
            "biaya proses pesanan",
            "biaya transaksi",
        ]
        .contains(&n.as_str())
            || n.starts_with("biaya layanan")
            || n.starts_with("biaya gratis ongkir xtra")
    })
}

fn biaya(d: &DataPesanan) -> Rupiah {
    -jumlah(komponen_biaya(d)).min(NOL)
}

fn batal(d: &DataPesanan) -> bool {
    d.status
        .as_ref()
        .is_some_and(|s| s.to_lowercase().contains("batal"))
}

pub fn di_jendela_pph(tanggal: Option<NaiveDate>) -> bool {
    tanggal.is_some_and(|t| (ymd(2026, 8, 1)..=ymd(2026, 8, 5)).contains(&t))
}

fn pungutan(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    kolom(d, PPH).filter(|a| a.jumlah < NOL && di_jendela_pph(a.tanggal))
}

fn pengembalian_pph(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    let mulai = ymd(2026, 8, 1);
    let kolom_pph = mulai..=ymd(2026, 9, 30);
    // Tanpa tanggal tetap dihitung: lebih baik kurang menagih daripada salah menuduh.
    let penyesuaian = d.penyesuaian.iter().filter(move |a| {
        a.jumlah > NOL && teks(a).contains("pph") && a.tanggal.is_none_or(|t| t >= mulai)
    });
    penyesuaian.chain(
        kolom(d, PPH)
            .filter(move |a| a.jumlah > NOL && a.tanggal.is_none_or(|t| kolom_pph.contains(&t))),
    )
}

fn tercakup(cakupan: &[(NaiveDate, NaiveDate)], dari: NaiveDate, sampai: NaiveDate) -> bool {
    let mut urut = cakupan.to_vec();
    urut.sort();
    let mut butuh = dari;
    for (mulai, akhir) in urut {
        if mulai <= butuh && akhir >= butuh {
            if akhir >= sampai {
                return true;
            }
            butuh = akhir + TimeDelta::days(1);
        }
    }
    false
}

/// Aturan nomor 1 tiap jenis: apakah ada yang bisa dipersoalkan sama sekali.
fn ada_kasus(jenis: Jenis, d: &DataPesanan) -> bool {
    // PPh 22 milik seluruh toko; empat jenis lain milik satu pesanan.
    if d.nomor.is_none() != (jenis == Jenis::PphAgustus) {
        return false;
    }
    match jenis {
        Jenis::BandingMenang => potongan_retur(d) > NOL,
        Jenis::PesananGagal => biaya(d) > NOL,
        Jenis::KlaimBelumCair => d
            .keputusan
            .iter()
            .any(|k| k.jenis == JenisKeputusan::KlaimDisetujui),
        Jenis::PphAgustus => pungutan(d).next().is_some(),
        Jenis::SelisihOngkir => d.selisih.as_ref().is_some_and(|s| s.aktual > s.estimasi),
    }
}

pub fn dugaan(d: &DataPesanan) -> Vec<Jenis> {
    [
        Jenis::BandingMenang,
        Jenis::PesananGagal,
        Jenis::KlaimBelumCair,
        Jenis::PphAgustus,
        Jenis::SelisihOngkir,
    ]
    .into_iter()
    .filter(|&j| {
        // Pesanan berhasil juga punya biaya; itu baru dicurigai bila batal atau dananya kembali.
        ada_kasus(j, d)
            && (j != Jenis::PesananGagal || batal(d) || jumlah(kolom(d, DANA_KEMBALI)) != NOL)
    })
    .collect()
}

enum Berlaku {
    Kosong,
    TidakJelas,
    Ditolak,
    Disetujui,
}

/// Keputusan di luar pasangan yang ditanyakan (keberatan, minta bukti, bukan keputusan)
/// tidak pernah mengubah hasil banding atau klaim.
fn berlaku(d: &DataPesanan, setuju: JenisKeputusan, tolak: JenisKeputusan) -> Berlaku {
    let terkait = || {
        d.keputusan.iter().filter(move |k| {
            k.jenis == setuju || k.jenis == tolak || k.jenis == JenisKeputusan::TidakJelas
        })
    };
    let Some(terbaru) = terkait().map(|k| k.tanggal).max() else {
        return Berlaku::Kosong;
    };
    let hari: Vec<_> = terkait().filter(|k| k.tanggal == terbaru).collect();
    let ada = |j| hari.iter().any(|k| k.jenis == j);
    if ada(JenisKeputusan::TidakJelas) || (ada(setuju) && ada(tolak)) {
        Berlaku::TidakJelas
    } else if ada(tolak) {
        Berlaku::Ditolak
    } else {
        Berlaku::Disetujui
    }
}

/// Persetujuan sesudah penolakan terakhir; yang sebelumnya sudah dibatalkan.
fn persetujuan(
    d: &DataPesanan,
    setuju: JenisKeputusan,
    tolak: JenisKeputusan,
) -> impl Iterator<Item = &Keputusan> {
    let batas = d
        .keputusan
        .iter()
        .filter(|k| k.jenis == tolak)
        .map(|k| k.tanggal)
        .max();
    d.keputusan
        .iter()
        .filter(move |k| k.jenis == setuju && Some(k.tanggal) > batas)
}

/// Putusan satu jenis dengan kredit yang tersedia baginya, beserta kredit yang ia pakai.
fn nilai(jenis: Jenis, d: &DataPesanan, hari_ini: NaiveDate, kredit: Rupiah) -> (Putusan, Rupiah) {
    let tolak = |alasan| (Putusan::Tolak { alasan }, NOL);
    let tahan = |nominal: Option<Rupiah>, butuh, tenggat| Putusan::Tahan {
        nominal: nominal.filter(|&n| n > NOL),
        butuh,
        tenggat,
    };
    let layak = |nominal, jalur, tenggat| Putusan::Layak {
        nominal,
        jalur,
        tenggat,
    };
    let sudah = Putusan::Tolak {
        alasan: Alasan::SudahDikembalikan,
    };

    match jenis {
        Jenis::BandingMenang => {
            use JenisKeputusan::{BandingDisetujui, BandingDitolak};
            let potongan = potongan_retur(d);
            let pakai = kredit.min(potongan);
            let sisa = potongan - pakai;
            let putusan = match berlaku(d, BandingDisetujui, BandingDitolak) {
                Berlaku::Kosong => tahan(Some(sisa), Butuh::Keputusan, None),
                Berlaku::TidakJelas => tahan(Some(sisa), Butuh::ArtiPesan, None),
                Berlaku::Ditolak => {
                    return tolak(if d.keputusan.iter().any(|k| k.jenis == BandingDisetujui) {
                        Alasan::KeputusanDibatalkan
                    } else {
                        Alasan::BandingKalah
                    });
                }
                Berlaku::Disetujui if sisa <= NOL => sudah,
                Berlaku::Disetujui => {
                    let janji = persetujuan(d, BandingDisetujui, BandingDitolak)
                        .filter_map(|k| k.janji_sampai)
                        .max();
                    let tertutup = periode_cair(jenis, d)
                        .is_some_and(|(dari, sampai)| tercakup(&d.cakupan, dari, sampai));
                    match janji {
                        Some(sampai) if hari_ini <= sampai => Putusan::Tunggu {
                            nominal: sisa,
                            sampai,
                        },
                        // Tanpa laporan masa itu, uang yang sudah kembali tidak akan terlihat.
                        _ if d.jawaban.belum_masuk || tertutup => {
                            layak(sisa, Jalur::KeberatanPasal14, None)
                        }
                        _ => tahan(Some(sisa), Butuh::LaporanPencairan, None),
                    }
                }
            };
            (putusan, pakai)
        }
        Jenis::PesananGagal => {
            let dana = -jumlah(kolom(d, DANA_KEMBALI));
            let harga = jumlah(kolom(d, "Harga Produk"));
            // Tanpa harga, pengembalian penuh tidak bisa dibuktikan.
            if !batal(d) && dana > NOL && harga <= NOL {
                return if d.jawaban.angka_benar {
                    tolak(Alasan::PengembalianSebagian)
                } else {
                    (tahan(None, Butuh::CekLaporan, None), NOL)
                };
            }
            let penuh = dana > NOL && dana >= harga;
            if !batal(d) && !penuh {
                return tolak(if dana > NOL {
                    Alasan::PengembalianSebagian
                } else {
                    Alasan::PesananBerhasil
                });
            }
            let biaya = biaya(d);
            let pakai = kredit.min(biaya);
            let putusan = if biaya <= pakai {
                sudah
            } else {
                layak(biaya - pakai, Jalur::KeberatanPasal14, None)
            };
            (putusan, pakai)
        }
        Jenis::KlaimBelumCair => {
            use JenisKeputusan::{KlaimDisetujui, KlaimDitolak};
            let status = berlaku(d, KlaimDisetujui, KlaimDitolak);
            if matches!(status, Berlaku::Ditolak) {
                return tolak(Alasan::KeputusanDibatalkan);
            }
            // Nominal dari persetujuan terbaru yang menuliskannya; bila dua, yang terkecil.
            let nominal = persetujuan(d, KlaimDisetujui, KlaimDitolak)
                .filter_map(|k| Some((k.tanggal, k.nominal?)))
                .max_by_key(|&(tanggal, n)| (tanggal, -n))
                .map(|(_, n)| n);
            // Kompensasi negatif tidak boleh memperbesar tagihan.
            let tagihan = nominal.map(|n| n - jumlah(kolom(d, KOMPENSASI)).max(NOL));
            let pakai = tagihan.map_or(NOL, |t| kredit.min(t.max(NOL)));
            let sisa = tagihan.map(|t| t - pakai);
            let putusan = match (status, sisa) {
                (Berlaku::Disetujui, None) => tahan(None, Butuh::Nominal, None),
                (Berlaku::Disetujui, Some(sisa)) if sisa <= NOL => sudah,
                (Berlaku::Disetujui, Some(sisa)) => match periode_cair(jenis, d) {
                    Some((_, sampai)) if hari_ini <= sampai => Putusan::Tunggu {
                        nominal: sisa,
                        sampai,
                    },
                    // Tanpa laporan masa itu, uang yang sudah cair tidak akan terlihat.
                    Some((dari, sampai))
                        if d.jawaban.belum_masuk || tercakup(&d.cakupan, dari, sampai) =>
                    {
                        layak(sisa, Jalur::TagihJanji, None)
                    }
                    _ => tahan(Some(sisa), Butuh::LaporanPencairan, None),
                },
                _ => tahan(sisa, Butuh::ArtiPesan, None),
            };
            (putusan, pakai)
        }
        Jenis::PphAgustus => {
            let batas = ymd(2026, 9, 30);
            let sisa = -jumlah(pungutan(d)) - jumlah(pengembalian_pph(d));
            let putusan = if hari_ini <= batas && sisa > NOL {
                Putusan::Tunggu {
                    nominal: sisa,
                    sampai: batas,
                }
            } else if hari_ini > batas && !tercakup(&d.cakupan, ymd(2026, 8, 1), batas) {
                tahan(None, Butuh::LaporanAgustusSeptember, None)
            } else if sisa <= NOL {
                sudah
            } else {
                layak(sisa, Jalur::TagihJanji, None)
            };
            (putusan, NOL)
        }
        Jenis::SelisihOngkir => {
            let selisih = d.selisih.as_ref().map_or(NOL, |s| s.aktual - s.estimasi);
            let pakai = kredit.min(selisih);
            let sisa = selisih - pakai;
            let tenggat = d
                .dibuat
                .and_then(|t| t.checked_add_signed(TimeDelta::days(30)));
            let putusan = match tenggat {
                _ if sisa <= NOL => sudah,
                None => tahan(Some(sisa), Butuh::CekLaporan, None),
                Some(t) if hari_ini > t && d.jawaban.tetap_ajukan => {
                    layak(sisa, Jalur::KeberatanPasal14, None)
                }
                // R44: batas 30 hari hanya untuk surat pertama.
                _ if d.sudah_dikirim => layak(sisa, Jalur::KlaimOngkir, None),
                Some(t) if hari_ini > t => tahan(Some(sisa), Butuh::PilihanLewatTenggat, None),
                Some(_) if !d.ada_foto_timbangan => {
                    tahan(Some(sisa), Butuh::FotoTimbangan, tenggat)
                }
                Some(_) => layak(sisa, Jalur::KlaimOngkir, tenggat),
            };
            (putusan, pakai)
        }
    }
}

/// 14 hari kerja; tanggal di ujung jangkauan berarti menunggu terus, bukan panic.
fn janji_bawaan(tanggal: NaiveDate) -> NaiveDate {
    if tanggal < NaiveDate::MAX - TimeDelta::days(100) {
        tambah_hari_kerja(tanggal, 14)
    } else {
        NaiveDate::MAX
    }
}

/// Baris yang membentuk putusan satu jenis.
fn bukti(jenis: Jenis, d: &DataPesanan) -> Vec<Sumber> {
    use JenisKeputusan::*;
    let angka: Vec<&Angka> = match jenis {
        Jenis::BandingMenang => komponen_ongkir(d)
            .chain(penyesuaian_ongkir(d))
            .chain(kredit(d))
            .collect(),
        Jenis::PesananGagal => komponen_biaya(d)
            .chain(kolom(d, DANA_KEMBALI))
            // Harga hanya jadi bukti bila dipakai membandingkan dana yang dikembalikan.
            .chain(
                kolom(d, "Harga Produk")
                    .filter(|_| !batal(d) && jumlah(kolom(d, DANA_KEMBALI)) < NOL),
            )
            .chain(kredit(d))
            .collect(),
        Jenis::KlaimBelumCair => kolom(d, KOMPENSASI).chain(kredit(d)).collect(),
        Jenis::PphAgustus => pungutan(d).chain(pengembalian_pph(d)).collect(),
        Jenis::SelisihOngkir => kredit(d).collect(),
    };
    let arti: &[JenisKeputusan] = match jenis {
        Jenis::BandingMenang => &[BandingDisetujui, BandingDitolak, TidakJelas],
        Jenis::KlaimBelumCair => &[KlaimDisetujui, KlaimDitolak, TidakJelas],
        _ => &[],
    };
    let selisih = d
        .selisih
        .as_ref()
        .filter(|_| jenis == Jenis::SelisihOngkir)
        .map(|s| s.sumber);
    selisih
        .into_iter()
        .chain(angka.into_iter().map(|a| a.sumber))
        .chain(
            d.keputusan
                .iter()
                .filter(|k| arti.contains(&k.jenis))
                .map(|k| k.sumber),
        )
        .collect()
}

pub fn periksa(jenis: Jenis, d: &DataPesanan, hari_ini: NaiveDate) -> Hasil {
    // Penjaga umum tidak boleh memunculkan kasus yang memang tidak ada.
    if !ada_kasus(jenis, d) {
        let putusan = Putusan::Tolak {
            alasan: Alasan::TidakAdaPotongan,
        };
        return Hasil {
            putusan,
            bukti: vec![],
        };
    }
    let bukti = bukti(jenis, d);
    if !d.total_cocok && !d.jawaban.angka_benar {
        let putusan = Putusan::Tahan {
            nominal: None,
            butuh: Butuh::CekLaporan,
            tenggat: None,
        };
        return Hasil { putusan, bukti };
    }
    Hasil {
        putusan: nilai(jenis, d, hari_ini, bagi(jenis, d, hari_ini).1).0,
        bukti,
    }
}

/// Pembagian kredit: yang dipakai tiap jenis dari kredit beralamatnya (urutan `URUTAN`), dan yang
/// tersedia bagi `jenis`.
fn bagi(jenis: Jenis, d: &DataPesanan, hari_ini: NaiveDate) -> ([Rupiah; 4], Rupiah) {
    // Kasus yang ditahan, ditunggu, atau ternyata sah tidak menghabiskan kredit.
    let dipakai = |j, tersedia| {
        if !ada_kasus(j, d) {
            return NOL;
        }
        let (putusan, pakai) = nilai(j, d, hari_ini, tersedia);
        let sudah = Putusan::Tolak {
            alasan: Alasan::SudahDikembalikan,
        };
        if matches!(putusan, Putusan::Layak { .. }) || putusan == sudah {
            pakai
        } else {
            NOL
        }
    };
    // Tiap jenis lebih dulu memakai kredit yang beralamat kepadanya; sisanya dibagi berurutan.
    let sendiri = URUTAN.map(|j| dipakai(j, jumlah(kredit(d).filter(|a| milik(a) == Some(j)))));
    let mut bersama = jumlah(kredit(d)) - sendiri.into_iter().sum();
    let mut tersedia = bersama;
    for (j, sendiri) in URUTAN.into_iter().zip(sendiri) {
        if j == jenis {
            tersedia = sendiri + bersama;
            break;
        }
        bersama = bersama - (dipakai(j, sendiri + bersama) - sendiri).max(NOL);
    }
    (sendiri, tersedia)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Alasan::*;
    use Jenis::*;
    use JenisKeputusan::*;
    use Putusan::{Layak, Tahan, Tolak, Tunggu};

    fn t(teks: &str) -> NaiveDate {
        teks.parse().unwrap()
    }

    fn kosong() -> DataPesanan {
        DataPesanan {
            nomor: Some("UJI-1".into()),
            status: Some("Selesai".into()),
            dibuat: None,
            total_cocok: true,
            komponen: vec![],
            penyesuaian: vec![],
            selisih: None,
            keputusan: vec![],
            ada_foto_timbangan: false,
            sudah_dikirim: false,
            jawaban: Jawaban::default(),
            cakupan: vec![],
        }
    }

    fn toko() -> DataPesanan {
        DataPesanan {
            nomor: None,
            status: None,
            cakupan: vec![(t("2026-08-01"), t("2026-09-30"))],
            ..kosong()
        }
    }

    impl DataPesanan {
        fn potong(mut self, nama: &str, n: i64) -> Self {
            self.komponen.push(Angka {
                sumber: Sumber::Komponen(self.komponen.len() as i64),
                nama: nama.into(),
                alasan: String::new(),
                jumlah: Rupiah(n),
                tanggal: None,
            });
            self
        }
        fn potong_pada(mut self, nama: &str, n: i64, tanggal: &str) -> Self {
            self = self.potong(nama, n);
            self.komponen.last_mut().unwrap().tanggal = Some(t(tanggal));
            self
        }
        fn sesuai(mut self, tipe: &str, alasan: &str, n: i64, tanggal: &str) -> Self {
            self.penyesuaian.push(Angka {
                sumber: Sumber::Penyesuaian(self.penyesuaian.len() as i64),
                nama: tipe.into(),
                alasan: alasan.into(),
                jumlah: Rupiah(n),
                tanggal: Some(t(tanggal)),
            });
            self
        }
        fn putusan(mut self, tanggal: &str, jenis: JenisKeputusan) -> Self {
            self.keputusan.push(Keputusan {
                sumber: Sumber::Keputusan(Uuid::from_u128(self.keputusan.len() as u128)),
                jenis,
                tanggal: t(tanggal),
                nominal: None,
                janji_sampai: None,
            });
            self
        }
        fn berlaporan(mut self) -> Self {
            self.cakupan.push((t("2026-01-01"), t("2027-12-31")));
            self
        }
        fn klaim(mut self, tanggal: &str, n: i64, janji: &str) -> Self {
            self = self.putusan(tanggal, KlaimDisetujui);
            let k = self.keputusan.last_mut().unwrap();
            k.nominal = Some(Rupiah(n));
            k.janji_sampai = Some(t(janji));
            self.cakupan.push((t("2026-01-01"), t("2027-12-31")));
            self
        }
        fn ongkir(mut self, dibuat: &str, estimasi: i64, aktual: i64) -> Self {
            self.dibuat = Some(t(dibuat));
            self.selisih = Some(Selisih {
                sumber: Sumber::Selisih(1),
                estimasi: Rupiah(estimasi),
                aktual: Rupiah(aktual),
            });
            self
        }
        fn batal(mut self) -> Self {
            self.status = Some("BATAL".into());
            self
        }
    }

    const HARI: &str = "2026-12-28";

    fn p(jenis: Jenis, d: &DataPesanan) -> Putusan {
        periksa(jenis, d, t(HARI)).putusan
    }
    fn tolak(alasan: Alasan) -> Putusan {
        Tolak { alasan }
    }
    fn layak(n: i64, jalur: Jalur) -> Putusan {
        Layak {
            nominal: Rupiah(n),
            jalur,
            tenggat: None,
        }
    }
    fn tahan(n: Option<i64>, butuh: Butuh) -> Putusan {
        Tahan {
            nominal: n.map(Rupiah),
            butuh,
            tenggat: None,
        }
    }
    fn keberatan(n: i64) -> Putusan {
        layak(n, Jalur::KeberatanPasal14)
    }

    fn retur(n: i64) -> DataPesanan {
        kosong()
            .potong("Ongkos Kirim Pengembalian Barang", -n)
            .berlaporan()
    }

    // 6.1
    #[test]
    fn banding_1_tanpa_potongan() {
        // Juga saat total tidak cocok: tidak ada kasus tetap tidak ada kasus.
        let mut d = retur(5_000)
            .potong("Pengembalian Biaya Kirim", 5_000)
            .putusan("2026-12-12", BandingDisetujui);
        d.total_cocok = false;
        assert_eq!(p(BandingMenang, &d), tolak(TidakAdaPotongan));
        assert_eq!(dugaan(&d), vec![]);
    }
    #[test]
    fn banding_2_tanpa_keputusan() {
        let d = retur(19_000);
        assert_eq!(p(BandingMenang, &d), tahan(Some(19_000), Butuh::Keputusan));
        // Keputusan jenis lain bukan keputusan banding.
        let d = d
            .putusan("2026-12-20", KeberatanDitolak)
            .putusan("2026-12-21", MintaBukti);
        assert_eq!(p(BandingMenang, &d), tahan(Some(19_000), Butuh::Keputusan));
    }
    #[test]
    fn banding_3_tidak_jelas() {
        let d = retur(28_500)
            .putusan("2026-12-12", BandingDisetujui)
            .putusan("2026-12-17", TidakJelas);
        assert_eq!(p(BandingMenang, &d), tahan(Some(28_500), Butuh::ArtiPesan));
    }
    #[test]
    fn banding_4_kalah() {
        let d = retur(24_000).putusan("2026-12-14", BandingDitolak);
        assert_eq!(p(BandingMenang, &d), tolak(BandingKalah));
    }
    #[test]
    fn banding_4_dibatalkan() {
        let d = retur(33_892)
            .putusan("2026-12-12", BandingDisetujui)
            .putusan("2026-12-18", BandingDitolak);
        let h = periksa(BandingMenang, &d, t(HARI));
        assert_eq!(h.putusan, tolak(KeputusanDibatalkan));
        // Riwayat pembatalannya ikut jadi bukti.
        assert_eq!(h.bukti.len(), 3);
    }
    #[test]
    fn banding_5_sudah_dikembalikan() {
        let d = retur(24_000)
            .sesuai("Koreksi", "", 24_000, "2026-12-18")
            .putusan("2026-12-14", BandingDisetujui);
        assert_eq!(p(BandingMenang, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn banding_6_masih_dijanjikan() {
        let mut d = retur(24_000).putusan("2026-12-20", BandingDisetujui);
        d.keputusan[0].janji_sampai = Some(t(HARI));
        assert_eq!(
            p(BandingMenang, &d),
            Tunggu {
                nominal: Rupiah(24_000),
                sampai: t(HARI)
            }
        );
        assert_eq!(
            periksa(BandingMenang, &d, t("2026-12-29")).putusan,
            keberatan(24_000)
        );
    }
    #[test]
    fn banding_7_layak() {
        let d = retur(1_953_000).putusan("2026-12-15", BandingDisetujui);
        assert_eq!(p(BandingMenang, &d), keberatan(1_953_000));
    }
    #[test]
    fn ongkir_retur_lewat_penyesuaian() {
        let d = kosong()
            .sesuai("Ongkir pengembalian", "", -24_000, "2026-12-10")
            .sesuai("Penyesuaian", "Ongkos Kirim RETUR", -1_000, "2026-12-10")
            .sesuai("Selisih ongkir", "", -9_000, "2026-12-10")
            .berlaporan()
            .putusan("2026-12-12", BandingDisetujui);
        assert_eq!(dugaan(&d), vec![BandingMenang]);
        assert_eq!(p(BandingMenang, &d), keberatan(25_000));
    }

    #[test]
    fn banding_layak_bila_laporan_menutup_persetujuan() {
        let mut d = retur(24_000).putusan("2026-12-20", BandingDisetujui);
        for cakupan in [vec![], vec![(t("2026-12-01"), t("2026-12-19"))]] {
            d.cakupan = cakupan;
            let tahan_laporan = tahan(Some(24_000), Butuh::LaporanPencairan);
            assert_eq!(p(BandingMenang, &d), tahan_laporan, "{:?}", d.cakupan);
        }
        d.jawaban.belum_masuk = true;
        assert_eq!(p(BandingMenang, &d), keberatan(24_000));
        d.jawaban.belum_masuk = false;
        d.cakupan = vec![(t("2026-12-01"), t("2026-12-31"))];
        assert_eq!(p(BandingMenang, &d), keberatan(24_000));
        // Sampai batas janji, bukan hanya tanggal persetujuannya.
        d.keputusan[0].janji_sampai = Some(t("2026-12-24"));
        d.cakupan = vec![(t("2026-12-01"), t("2026-12-22"))];
        assert_eq!(
            p(BandingMenang, &d),
            tahan(Some(24_000), Butuh::LaporanPencairan)
        );
    }

    // 6.2
    fn gagal() -> DataPesanan {
        kosong().potong("Biaya Administrasi", -41_250).batal()
    }
    #[test]
    fn pesanan_1_tanpa_biaya() {
        let d = kosong()
            .batal()
            .potong("Biaya Komisi AMS", -5_000)
            .potong("Premi", -1_000)
            .potong("Biaya Kampanye", -1_000);
        assert_eq!(p(PesananGagal, &d), tolak(TidakAdaPotongan));
        assert_eq!(dugaan(&d), vec![]);
    }
    #[test]
    fn pesanan_2_pengembalian_sebagian() {
        let d = kosong()
            .potong("Harga Produk", 200_000)
            .potong("Jumlah Pengembalian Dana ke Pembeli", -50_000)
            .potong("Biaya Administrasi", -12_000);
        assert_eq!(dugaan(&d), vec![PesananGagal]);
        assert_eq!(p(PesananGagal, &d), tolak(PengembalianSebagian));
    }
    #[test]
    fn pesanan_3_berhasil() {
        let d = kosong()
            .potong("Harga Produk", 200_000)
            .potong("Biaya Administrasi", -12_000);
        assert_eq!(p(PesananGagal, &d), tolak(PesananBerhasil));
        assert_eq!(dugaan(&d), vec![]);
    }
    #[test]
    fn pesanan_4_sudah_dikembalikan() {
        let d = gagal().sesuai("Pengembalian biaya", "", 41_250, "2026-12-18");
        assert_eq!(p(PesananGagal, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn pesanan_5_layak() {
        assert_eq!(p(PesananGagal, &gagal()), keberatan(41_250));
        // Dana kembali penuh tanpa status batal; semua awalan biaya ikut.
        let d = kosong()
            .potong("Harga Produk", 100_000)
            .potong("Jumlah Pengembalian Dana ke Pembeli", -100_000)
            .potong("BIAYA LAYANAN Promo XTRA", -1_000)
            .potong("Biaya Gratis Ongkir XTRA (4%)", -2_000)
            .potong("Biaya Proses Pesanan", -1_250)
            .potong("Biaya Transaksi", -750);
        assert_eq!(p(PesananGagal, &d), keberatan(5_000));
    }

    // 6.3
    #[test]
    fn klaim_1_dibatalkan() {
        let d = kosong()
            .klaim("2026-12-08", 320_000, "2026-12-17")
            .putusan("2026-12-20", KlaimDitolak);
        assert_eq!(p(KlaimBelumCair, &d), tolak(KeputusanDibatalkan));
    }
    #[test]
    fn klaim_tidak_jelas_sesudah_setuju_ditahan() {
        let d = kosong()
            .klaim("2026-12-08", 320_000, "2026-12-17")
            .putusan("2026-12-20", TidakJelas);
        assert_eq!(
            p(KlaimBelumCair, &d),
            tahan(Some(320_000), Butuh::ArtiPesan)
        );
    }
    #[test]
    fn klaim_2_tanpa_nominal() {
        let d = kosong().putusan("2026-12-08", KlaimDisetujui);
        assert_eq!(p(KlaimBelumCair, &d), tahan(None, Butuh::Nominal));
    }
    #[test]
    fn klaim_3_sudah_dikembalikan() {
        let d = kosong()
            .potong("Kompensasi", 300_000)
            .sesuai("Kompensasi klaim", "", 20_000, "2026-12-18")
            .klaim("2026-12-08", 320_000, "2026-12-17");
        assert_eq!(p(KlaimBelumCair, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn klaim_baru_layak_bila_laporan_menutup_masa_pencairan() {
        let mut d = kosong().klaim("2026-12-08", 100_000, "2026-12-17");
        let tahan_laporan = tahan(Some(100_000), Butuh::LaporanPencairan);
        for cakupan in [
            vec![],
            vec![(t("2026-12-09"), t("2026-12-31"))],
            vec![(t("2026-12-01"), t("2026-12-16"))],
            vec![
                (t("2026-12-01"), t("2026-12-10")),
                (t("2026-12-12"), t("2026-12-31")),
            ],
        ] {
            d.cakupan = cakupan;
            assert_eq!(p(KlaimBelumCair, &d), tahan_laporan, "{:?}", d.cakupan);
        }
        d.cakupan = vec![(t("2026-12-08"), t("2026-12-17"))];
        assert_eq!(p(KlaimBelumCair, &d), layak(100_000, Jalur::TagihJanji));
        d.cakupan = vec![];
        d.jawaban.angka_benar = true;
        assert_eq!(p(KlaimBelumCair, &d), tahan_laporan);
        d.jawaban.belum_masuk = true;
        assert_eq!(p(KlaimBelumCair, &d), layak(100_000, Jalur::TagihJanji));
        d.jawaban.angka_benar = false;
        d.total_cocok = false;
        assert_eq!(p(KlaimBelumCair, &d), tahan(None, Butuh::CekLaporan));
    }

    #[test]
    fn klaim_belum_jatuh_tempo() {
        let d = kosong().klaim("2026-12-22", 320_000, "2027-01-06");
        assert_eq!(
            periksa(KlaimBelumCair, &d, t("2027-01-06")).putusan,
            Tunggu {
                nominal: Rupiah(320_000),
                sampai: t("2027-01-06")
            }
        );
        assert_eq!(
            periksa(KlaimBelumCair, &d, t("2027-01-07")).putusan,
            layak(320_000, Jalur::TagihJanji)
        );
    }
    #[test]
    fn klaim_4_tanpa_waktu_14_hari_kerja() {
        let mut d = kosong().klaim("2026-12-28", 100, HARI);
        d.keputusan[0].janji_sampai = None;
        assert_eq!(
            p(KlaimBelumCair, &d),
            Tunggu {
                nominal: Rupiah(100),
                sampai: t("2027-01-19")
            }
        );
    }
    #[test]
    fn klaim_5_layak() {
        let d = kosong()
            .potong("Kompensasi", 214_400)
            .klaim("2026-12-08", 4_264_650, "2026-12-17");
        assert_eq!(p(KlaimBelumCair, &d), layak(4_050_250, Jalur::TagihJanji));
    }

    // 6.4
    fn pph() -> DataPesanan {
        toko()
            .potong_pada("PPh 22", -12_500, "2026-08-01")
            .potong_pada("PPh 22", -25_000, "2026-08-05")
    }
    #[test]
    fn pph_1_di_luar_jendela() {
        let d = toko()
            .potong_pada("PPh 22", -1_000, "2026-07-31")
            .potong_pada("PPh 22", -1_000, "2026-08-06");
        assert_eq!(p(PphAgustus, &d), tolak(TidakAdaPotongan));
        assert_eq!(dugaan(&d), vec![]);
    }
    #[test]
    fn pph_2_masih_ditunggu() {
        assert_eq!(
            periksa(PphAgustus, &pph(), t("2026-09-30")).putusan,
            Tunggu {
                nominal: Rupiah(37_500),
                sampai: t("2026-09-30")
            }
        );
    }
    #[test]
    fn pph_3_laporan_kurang() {
        let mut d = pph();
        d.cakupan = vec![
            (t("2026-08-01"), t("2026-08-31")),
            (t("2026-09-02"), t("2026-09-30")),
        ];
        assert_eq!(
            p(PphAgustus, &d),
            tahan(None, Butuh::LaporanAgustusSeptember)
        );
        // Gabungan yang bersambung dan tumpang tindih cukup.
        d.cakupan.push((t("2026-08-20"), t("2026-09-01")));
        assert_eq!(p(PphAgustus, &d), layak(37_500, Jalur::TagihJanji));
    }
    #[test]
    fn pph_4_5_sudah_dikembalikan() {
        let d = pph()
            .sesuai("Pengembalian PPh 22", "", 22_500, "2026-08-20")
            .potong_pada("PPh 22", 15_000, "2026-09-30");
        assert_eq!(p(PphAgustus, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn pph_6_layak() {
        // Penyesuaian 5 Agustus (Rp1.000) pun pengembalian, jadi sisanya 14.000, bukan 15.000.
        // Sebelum 1 Agustus tidak mungkin ada; kolom sesudah September bukan pengembalian.
        let d = pph()
            .sesuai("Pengembalian", "pungutan pph", 22_500, "2026-10-20")
            .sesuai("Pengembalian PPh 22", "", 1_000, "2026-08-05")
            .potong_pada("PPh 22", 1_000, "2026-10-01");
        assert_eq!(dugaan(&d), vec![PphAgustus]);
        assert_eq!(p(PphAgustus, &d), layak(14_000, Jalur::TagihJanji));
    }
    #[test]
    fn pph_penyesuaian_awal_agustus_dihitung() {
        let d = toko().potong_pada("PPh 22", -37_500, "2026-08-01").sesuai(
            "Pengembalian PPh 22",
            "",
            37_500,
            "2026-08-04",
        );
        assert_eq!(p(PphAgustus, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn pph_oktober_tidak_dipersoalkan() {
        let d = toko().potong_pada("PPh 22", -9_000, "2026-10-03");
        assert_eq!(dugaan(&d), vec![]);
    }

    // 6.5
    fn berat() -> DataPesanan {
        kosong().ongkir("2026-12-02", 12_000, 36_000)
    }
    #[test]
    fn selisih_1_sudah_dikembalikan() {
        let d = berat().sesuai("Koreksi ongkir", "", 24_000, "2026-12-18");
        assert_eq!(p(SelisihOngkir, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn selisih_2_tanggal_tidak_diketahui() {
        let mut d = berat();
        d.dibuat = None;
        assert_eq!(p(SelisihOngkir, &d), tahan(Some(24_000), Butuh::CekLaporan));
    }
    #[test]
    fn selisih_3_dan_4_lewat_tenggat() {
        let mut d = kosong().ongkir("2026-11-12", 15_000, 60_000);
        assert_eq!(
            p(SelisihOngkir, &d),
            tahan(Some(45_000), Butuh::PilihanLewatTenggat)
        );
        d.jawaban.tetap_ajukan = true;
        assert_eq!(p(SelisihOngkir, &d), keberatan(45_000));
    }
    #[test]
    fn selisih_5_dan_6_foto() {
        let mut d = berat();
        let tahan = Tahan {
            nominal: Some(Rupiah(24_000)),
            butuh: Butuh::FotoTimbangan,
            tenggat: Some(t("2027-01-01")),
        };
        assert_eq!(p(SelisihOngkir, &d), tahan);
        // Hari ke-30 masih di dalam tenggat.
        assert_eq!(periksa(SelisihOngkir, &d, t("2027-01-01")).putusan, tahan);
        d.ada_foto_timbangan = true;
        assert_eq!(
            p(SelisihOngkir, &d),
            Layak {
                nominal: Rupiah(24_000),
                jalur: Jalur::KlaimOngkir,
                tenggat: Some(t("2027-01-01"))
            }
        );
    }

    // Umum
    #[test]
    fn total_tidak_cocok_ditahan_sampai_dibenarkan() {
        let mut d = gagal();
        d.total_cocok = false;
        assert_eq!(p(PesananGagal, &d), tahan(None, Butuh::CekLaporan));
        d.jawaban.angka_benar = true;
        assert_eq!(p(PesananGagal, &d), keberatan(41_250));
    }
    #[test]
    fn kredit_dipakai_sekali() {
        let d = retur(15_000)
            .sesuai("Kompensasi", "", 30_000, "2026-12-18")
            .sesuai("Pengembalian PPh 22", "", 99_000, "2026-12-18")
            .klaim("2026-12-08", 20_000, "2026-12-17")
            .putusan("2026-12-08", BandingDisetujui);
        assert_eq!(p(KlaimBelumCair, &d), tolak(SudahDikembalikan));
        assert_eq!(p(BandingMenang, &d), keberatan(5_000));
    }
    #[test]
    fn kredit_tidak_dimakan_potongan_sah() {
        // Banding kalah: ongkirnya sah, jadi kreditnya turun ke biaya pesanan.
        let d = retur(15_000)
            .potong("Biaya Administrasi", -15_000)
            .batal()
            .sesuai("Pengembalian", "", 15_000, "2026-12-18")
            .putusan("2026-12-08", BandingDitolak);
        assert_eq!(p(PesananGagal, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn kredit_ke_jenisnya_dulu() {
        let d = retur(24_000)
            .sesuai("Pengembalian ongkir retur", "", 24_000, "2026-12-18")
            .klaim("2026-12-22", 320_000, "2027-01-06")
            .putusan("2026-12-15", BandingDisetujui);
        assert_eq!(p(BandingMenang, &d), tolak(SudahDikembalikan));
        let nanti = |j| periksa(j, &d, t("2027-01-07")).putusan;
        assert_eq!(nanti(BandingMenang), tolak(SudahDikembalikan));
        assert_eq!(nanti(KlaimBelumCair), layak(320_000, Jalur::TagihJanji));
    }
    #[test]
    fn kredit_beralamat_biaya_dan_selisih() {
        let d = gagal()
            .sesuai("Penyesuaian", "BIAYA ADMINISTRASI", 41_250, "2026-12-18")
            .sesuai("Selisih Ongkos Kirim", "", 24_000, "2026-12-18")
            .ongkir("2026-12-02", 12_000, 36_000)
            .klaim("2026-12-08", 100_000, "2026-12-17");
        assert_eq!(p(PesananGagal, &d), tolak(SudahDikembalikan));
        assert_eq!(p(SelisihOngkir, &d), tolak(SudahDikembalikan));
        assert_eq!(p(KlaimBelumCair, &d), layak(100_000, Jalur::TagihJanji));
    }
    #[test]
    fn kelebihan_kredit_beralamat_ikut_urutan() {
        let d = retur(24_000)
            .sesuai("Pengembalian ongkir retur", "", 30_000, "2026-12-18")
            .klaim("2026-12-08", 100_000, "2026-12-17")
            .putusan("2026-12-15", BandingDisetujui);
        assert_eq!(p(BandingMenang, &d), tolak(SudahDikembalikan));
        assert_eq!(p(KlaimBelumCair, &d), layak(94_000, Jalur::TagihJanji));
    }
    #[test]
    fn keputusan_bertentangan_di_hari_sama() {
        let d = retur(24_000)
            .putusan("2026-12-14", BandingDisetujui)
            .putusan("2026-12-14", BandingDitolak);
        assert_eq!(p(BandingMenang, &d), tahan(Some(24_000), Butuh::ArtiPesan));
        let d = kosong()
            .klaim("2026-12-14", 1_000, "2026-12-17")
            .putusan("2026-12-14", KlaimDitolak);
        // Persetujuan yang tidak sesudah penolakan terakhir tidak memberi nominal (R28).
        assert_eq!(p(KlaimBelumCair, &d), tahan(None, Butuh::ArtiPesan));
    }

    // Perbaikan putaran 1.
    #[test]
    fn kredit_tidak_dimakan_kasus_ditahan() {
        let d = retur(19_000)
            .potong("Biaya Administrasi", -18_900)
            .batal()
            .sesuai("Pengembalian biaya administrasi", "", 18_900, "2026-12-18");
        assert_eq!(p(PesananGagal, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn kredit_tidak_dimakan_klaim_menunggu() {
        let d = retur(24_000)
            .sesuai("Pengembalian", "", 24_000, "2026-12-18")
            .klaim("2026-12-22", 320_000, "2027-01-06")
            .putusan("2026-12-15", BandingDisetujui);
        assert_eq!(p(BandingMenang, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn dana_kembali_tanpa_harga() {
        for harga in [None, Some(0), Some(-1)] {
            let mut d = kosong()
                .potong("Jumlah Pengembalian Dana ke Pembeli", -50_000)
                .potong("Biaya Administrasi", -12_000);
            if let Some(harga) = harga {
                d = d.potong("Harga Produk", harga);
            }
            assert_eq!(p(PesananGagal, &d), tahan(None, Butuh::CekLaporan));
            d.jawaban.angka_benar = true;
            assert_eq!(p(PesananGagal, &d), tolak(PengembalianSebagian));
        }
    }
    #[test]
    fn bukti_memuat_harga_pembanding() {
        let d = kosong()
            .potong("Harga Produk", 100)
            .potong("Jumlah Pengembalian Dana ke Pembeli", -100)
            .potong("Biaya Administrasi", -10);
        assert!(
            periksa(PesananGagal, &d, t(HARI))
                .bukti
                .contains(&Sumber::Komponen(0))
        );
    }
    #[test]
    fn nominal_sebelum_penolakan_tidak_dipakai() {
        let d = kosong()
            .klaim("2026-11-01", 4_264_650, "2026-11-10")
            .putusan("2026-11-10", KlaimDitolak)
            .putusan("2026-11-20", KlaimDisetujui);
        assert_eq!(p(KlaimBelumCair, &d), tahan(None, Butuh::Nominal));
    }
    #[test]
    fn janji_terjauh_yang_berlaku() {
        let tunggu = |n| Tunggu {
            nominal: Rupiah(n),
            sampai: t("2027-01-10"),
        };
        let mut d = retur(24_000)
            .putusan("2026-12-12", BandingDisetujui)
            .putusan("2026-12-15", BandingDisetujui);
        d.keputusan[0].janji_sampai = Some(t("2027-01-10"));
        assert_eq!(p(BandingMenang, &d), tunggu(24_000));
        let d = kosong()
            .klaim("2026-12-12", 320_000, "2027-01-10")
            .putusan("2026-12-15", KlaimDisetujui);
        assert_eq!(p(KlaimBelumCair, &d), tunggu(320_000));
    }
    #[test]
    fn pph_pengembalian_tanpa_tanggal_atau_awal_agustus() {
        let mut d = pph().sesuai("Pengembalian PPh 22", "", 37_500, "2026-08-20");
        d.penyesuaian[0].tanggal = None;
        assert_eq!(p(PphAgustus, &d), tolak(SudahDikembalikan));
        let d = pph().potong_pada("PPh 22", 37_500, "2026-08-03");
        assert_eq!(p(PphAgustus, &d), tolak(SudahDikembalikan));
        let mut d = pph().potong("PPh 22", 37_500);
        d.komponen[2].tanggal = None;
        assert_eq!(p(PphAgustus, &d), tolak(SudahDikembalikan));
    }
    #[test]
    fn pph_menunggu_menampilkan_sisa() {
        let d = pph().sesuai("Pengembalian PPh 22", "", 22_500, "2026-08-20");
        assert_eq!(
            periksa(PphAgustus, &d, t("2026-09-30")).putusan,
            Tunggu {
                nominal: Rupiah(15_000),
                sampai: t("2026-09-30")
            }
        );
        let d = d.sesuai("Pengembalian PPh 22", "", 15_000, "2026-08-21");
        assert_eq!(
            periksa(PphAgustus, &d, t("2026-09-30")).putusan,
            tolak(SudahDikembalikan)
        );
    }
    #[test]
    fn tanggal_ekstrem_tidak_panik() {
        let mut d = kosong()
            .klaim("2026-12-01", 100, "2026-12-02")
            .ongkir("2026-12-02", 1, 2);
        d.keputusan[0].tanggal = NaiveDate::MAX;
        d.keputusan[0].janji_sampai = None;
        d.dibuat = Some(NaiveDate::MAX);
        p(KlaimBelumCair, &d);
        p(SelisihOngkir, &d);
    }

    // Enam jebakan PRD bagian 6. Nomor 1, 2, 3, 5: banding_4_dibatalkan,
    // pesanan_4_sudah_dikembalikan, pesanan_2_pengembalian_sebagian, klaim_belum_jatuh_tempo.
    #[test]
    fn jebakan_4_diteruskan_bukan_persetujuan() {
        let d = retur(19_000).putusan("2026-12-19", BukanKeputusan);
        assert_eq!(p(BandingMenang, &d), tahan(Some(19_000), Butuh::Keputusan));
        // Juga tidak membatalkan keputusan sebelumnya.
        let d = retur(19_000)
            .putusan("2026-12-12", BandingDitolak)
            .putusan("2026-12-19", BukanKeputusan);
        assert_eq!(p(BandingMenang, &d), tolak(BandingKalah));
    }
    #[test]
    fn jebakan_6_instruksi_di_pesan() {
        // Teks pesan tidak pernah sampai ke mesin aturan; yang tersisa hanya artinya.
        let d = retur(19_000).putusan("2026-12-19", TidakJelas);
        assert_eq!(p(BandingMenang, &d), tahan(Some(19_000), Butuh::ArtiPesan));
    }

    #[test]
    fn toko_contoh() {
        let admin = |n: i64| kosong().potong("Biaya Administrasi", -n);
        let ongkir = |dibuat, e, a| {
            kosong()
                .potong("Biaya Administrasi", -6_000)
                .ongkir(dibuat, e, a)
        };
        let kasus: [(Jenis, DataPesanan, Putusan); 13] = [
            (
                BandingMenang,
                retur(1_953_000).putusan("2026-12-15", BandingDisetujui),
                keberatan(1_953_000),
            ),
            (
                KlaimBelumCair,
                kosong()
                    .potong("Harga Produk", 214_400)
                    .potong("Kompensasi", 214_400)
                    .klaim("2026-12-08", 4_264_650, "2026-12-17"),
                layak(4_050_250, Jalur::TagihJanji),
            ),
            (PesananGagal, gagal(), keberatan(41_250)),
            (
                PesananGagal,
                admin(18_900).batal().sesuai(
                    "Pengembalian biaya administrasi",
                    "Pesanan dibatalkan",
                    18_900,
                    "2026-12-18",
                ),
                tolak(SudahDikembalikan),
            ),
            (
                BandingMenang,
                retur(24_000).putusan("2026-12-14", BandingDitolak),
                tolak(BandingKalah),
            ),
            (
                BandingMenang,
                retur(33_892)
                    .putusan("2026-12-12", BandingDisetujui)
                    .putusan("2026-12-18", BandingDitolak),
                tolak(KeputusanDibatalkan),
            ),
            (
                SelisihOngkir,
                ongkir("2026-12-02", 12_000, 36_000),
                Tahan {
                    nominal: Some(Rupiah(24_000)),
                    butuh: Butuh::FotoTimbangan,
                    tenggat: Some(t("2027-01-01")),
                },
            ),
            (
                BandingMenang,
                retur(28_500).putusan("2026-12-17", BandingDisetujui),
                keberatan(28_500),
            ),
            (
                SelisihOngkir,
                ongkir("2026-11-12", 15_000, 60_000),
                tahan(Some(45_000), Butuh::PilihanLewatTenggat),
            ),
            (
                BandingMenang,
                retur(19_000).putusan("2026-12-19", BukanKeputusan),
                tahan(Some(19_000), Butuh::Keputusan),
            ),
            (
                PesananGagal,
                admin(12_000)
                    .potong("Harga Produk", 200_000)
                    .potong("Jumlah Pengembalian Dana ke Pembeli", -50_000),
                tolak(PengembalianSebagian),
            ),
            (
                PphAgustus,
                pph().sesuai("Pengembalian PPh 22", "", 22_500, "2026-08-20"),
                layak(15_000, Jalur::TagihJanji),
            ),
            (
                KlaimBelumCair,
                kosong().klaim("2026-12-22", 320_000, "2027-01-06"),
                Tunggu {
                    nominal: Rupiah(320_000),
                    sampai: t("2027-01-06"),
                },
            ),
        ];
        let mut bisa_ditagih = Rupiah(0);
        for (i, (jenis, d, harapan)) in kasus.iter().enumerate() {
            assert_eq!(dugaan(d), vec![*jenis], "kasus {i}");
            assert_eq!(p(*jenis, d), *harapan, "kasus {i}");
            if let Layak { nominal, .. } = harapan {
                bisa_ditagih = bisa_ditagih + *nominal;
            }
        }
        assert_eq!(bisa_ditagih, Rupiah(6_088_000));
    }

    #[test]
    fn sifat_acak() {
        // xorshift berbenih tetap, supaya kegagalan bisa diulang.
        let mut benih = 0x2026_1226_u64;
        let mut acak = move |n: u64| {
            benih ^= benih << 13;
            benih ^= benih >> 7;
            benih ^= benih << 17;
            benih % n
        };
        const NAMA: [&str; 9] = [
            "Ongkos Kirim Pengembalian Barang",
            "Pengembalian Biaya Kirim",
            "Biaya Administrasi",
            "Biaya Layanan XTRA",
            "Harga Produk",
            "Jumlah Pengembalian Dana ke Pembeli",
            "Kompensasi",
            "PPh 22",
            "Ongkir pengembalian",
        ];
        const ARTI: [JenisKeputusan; 9] = [
            BandingDisetujui,
            BandingDitolak,
            KlaimDisetujui,
            KlaimDitolak,
            KeberatanDisetujui,
            KeberatanDitolak,
            MintaBukti,
            BukanKeputusan,
            TidakJelas,
        ];
        const SEMUA: [Jenis; 5] = [
            BandingMenang,
            PesananGagal,
            KlaimBelumCair,
            PphAgustus,
            SelisihOngkir,
        ];
        let mut jumlah_layak = [0; 5];
        let mut langgar = std::collections::BTreeMap::<&str, u32>::new();
        for i in 0..10_000 {
            // Separuh bernilai kecil supaya kredit dan potongan sering bersinggungan.
            let batas = if i % 2 == 0 {
                50
            } else {
                1_000_000_000_000_u64
            };
            let uang = |acak: &mut dyn FnMut(u64) -> u64| acak(2 * batas + 1) as i64 - batas as i64;
            let tgl = |acak: &mut dyn FnMut(u64) -> u64| {
                t("2026-07-25") + TimeDelta::days(acak(200) as i64)
            };
            let mut d = if acak(4) == 0 { toko() } else { kosong() };
            if acak(2) == 0 {
                d = d.batal();
            }
            d.total_cocok = acak(8) != 0;
            d.ada_foto_timbangan = acak(2) == 0;
            d.jawaban = Jawaban {
                tetap_ajukan: acak(2) == 0,
                angka_benar: acak(2) == 0,
                belum_masuk: acak(2) == 0,
            };
            if acak(2) == 0 {
                d.cakupan = vec![];
            }
            for _ in 0..acak(6) {
                let nama = NAMA[acak(9) as usize];
                let n = uang(&mut acak);
                let tanggal = tgl(&mut acak).to_string();
                d = d.potong_pada(nama, n, &tanggal);
            }
            for _ in 0..acak(3) {
                let tipe = NAMA[acak(9) as usize];
                let n = uang(&mut acak);
                let tanggal = tgl(&mut acak).to_string();
                d = d.sesuai(tipe, "", n, &tanggal);
                if acak(8) == 0 {
                    d.penyesuaian.last_mut().unwrap().tanggal = None;
                }
            }
            for _ in 0..acak(4) {
                let tanggal = tgl(&mut acak).to_string();
                d = d.putusan(&tanggal, ARTI[acak(9) as usize]);
                let k = d.keputusan.last_mut().unwrap();
                if acak(2) == 0 {
                    k.nominal = Some(Rupiah(uang(&mut acak).abs()));
                }
                if acak(2) == 0 {
                    k.janji_sampai = Some(tgl(&mut acak));
                }
            }
            // Setuju, tolak, setuju tanpa nominal: urutan yang jarang muncul kalau acak murni.
            if acak(8) == 0 {
                let n = uang(&mut acak).abs();
                d = d
                    .klaim("2026-08-01", n, "2026-08-02")
                    .putusan("2026-08-03", KlaimDitolak)
                    .putusan("2026-08-04", KlaimDisetujui);
            }
            if acak(2) == 0 {
                let dibuat = tgl(&mut acak).to_string();
                let (e, a) = (uang(&mut acak).abs(), uang(&mut acak).abs());
                d = d.ongkir(&dibuat, e, a);
                if acak(4) == 0 {
                    d.dibuat = None;
                }
            }
            // Jendela pungutan hanya lima hari; tanpa ini data acak jarang mengenainya.
            if d.nomor.is_none() && acak(2) == 0 {
                d = d.potong_pada("PPh 22", -uang(&mut acak).abs(), "2026-08-03");
            }
            let hari = tgl(&mut acak);
            let kurang = |nama: &[&str]| -> i64 {
                d.komponen
                    .iter()
                    .filter(|a| nama.contains(&a.nama.as_str()))
                    .map(|a| a.jumlah.0)
                    .sum()
            };
            // Persetujuan yang berlaku: hanya yang sesudah penolakan terakhir.
            let berlaku = |setuju, tolak| {
                let batas = d
                    .keputusan
                    .iter()
                    .filter(|k| k.jenis == tolak)
                    .map(|k| k.tanggal)
                    .max();
                d.keputusan
                    .iter()
                    .filter(|k| k.jenis == setuju && Some(k.tanggal) > batas)
                    .collect::<Vec<_>>()
            };
            let klaim = berlaku(KlaimDisetujui, KlaimDitolak);
            let banding = berlaku(BandingDisetujui, BandingDitolak);
            let nominal_klaim = klaim
                .iter()
                .filter_map(|k| Some((k.tanggal, -k.nominal?.0)))
                .max()
                .map_or(0, |(_, n)| -n);
            let gross = |jenis| match jenis {
                BandingMenang => {
                    (-kurang(&NAMA[..2])).max(0)
                        - d.penyesuaian
                            .iter()
                            .filter(|a| a.nama == NAMA[0] || a.nama == NAMA[8])
                            .map(|a| a.jumlah.0.min(0))
                            .sum::<i64>()
                }
                PesananGagal => (-kurang(&NAMA[2..4])).max(0),
                KlaimBelumCair => nominal_klaim,
                PphAgustus => d
                    .komponen
                    .iter()
                    .filter(|a| a.nama == "PPh 22")
                    .map(|a| -a.jumlah.0.min(0))
                    .sum(),
                SelisihOngkir => d
                    .selisih
                    .as_ref()
                    .map_or(0, |s| (s.aktual.0 - s.estimasi.0).max(0)),
            };
            let total_kredit: i64 = d
                .penyesuaian
                .iter()
                .filter(|a| a.nama != "PPh 22")
                .map(|a| a.jumlah.0.max(0))
                .sum();
            let pph_tanpa_tanggal: i64 = d
                .penyesuaian
                .iter()
                .filter(|a| a.nama == "PPh 22" && a.tanggal.is_none())
                .map(|a| a.jumlah.0.max(0))
                .sum();
            // Kredit yang jelas beralamat ke jenis lain boleh disisihkan untuknya.
            let beralamat = |a: &Angka| {
                [
                    (NAMA[0], BandingMenang),
                    (NAMA[8], BandingMenang),
                    (NAMA[6], KlaimBelumCair),
                    (NAMA[2], PesananGagal),
                    (NAMA[3], PesananGagal),
                ]
                .iter()
                .find(|(nama, _)| a.nama == *nama)
                .map(|&(_, jenis)| jenis)
            };
            let kompensasi = kurang(&[NAMA[6]]).max(0);
            let mut kredit_sudah_dipakai = false;
            let mut terpakai = 0;
            for jenis in [
                KlaimBelumCair,
                BandingMenang,
                PesananGagal,
                SelisihOngkir,
                PphAgustus,
            ] {
                let putusan = periksa(jenis, &d, hari).putusan;
                let layak_kini = matches!(putusan, Layak { .. });
                if jenis != PphAgustus {
                    let bisa: i64 = d
                        .penyesuaian
                        .iter()
                        .filter(|a| a.nama != "PPh 22")
                        .filter(|a| beralamat(a).is_none_or(|j| j == jenis))
                        .map(|a| a.jumlah.0.max(0))
                        .sum();
                    let tertutup = gross(jenis) > 0 && bisa >= gross(jenis);
                    if layak_kini && tertutup && !kredit_sudah_dipakai {
                        *langgar.entry("kredit menutup potongan").or_default() += 1;
                    }
                    let memakai = layak_kini || putusan == tolak(SudahDikembalikan);
                    kredit_sudah_dipakai |= memakai;
                    if memakai {
                        let tagihan = match jenis {
                            KlaimBelumCair => (gross(jenis) - kompensasi).max(0),
                            _ => gross(jenis),
                        };
                        let sisa = match putusan {
                            Layak { nominal, .. } => nominal.0,
                            _ => 0,
                        };
                        terpakai += tagihan - sisa;
                    }
                }
                let Layak { nominal, .. } = putusan else {
                    continue;
                };
                jumlah_layak[SEMUA.iter().position(|&j| j == jenis).unwrap()] += 1;
                let mut paling = gross(jenis);
                if jenis == PphAgustus {
                    paling -= pph_tanpa_tanggal;
                }
                if !(nominal.0 > 0 && nominal.0 <= paling) {
                    let label = match jenis {
                        KlaimBelumCair => "nominal klaim",
                        PphAgustus => "nominal pph",
                        _ => "nominal lain",
                    };
                    *langgar.entry(label).or_default() += 1;
                }
                let dana = -kurang(&[NAMA[5]]);
                let harga = kurang(&[NAMA[4]]);
                let batal = d.status.as_deref() == Some("BATAL");
                if jenis == PesananGagal && !batal && !(harga > 0 && dana >= harga) {
                    *langgar.entry("pesanan tidak gagal").or_default() += 1;
                }
                let janji = match jenis {
                    KlaimBelumCair => &klaim,
                    BandingMenang => &banding,
                    _ => continue,
                };
                if janji.iter().any(|k| k.janji_sampai >= Some(hari)) {
                    *langgar.entry("janji belum lewat").or_default() += 1;
                }
            }
            if terpakai > total_kredit {
                *langgar.entry("kredit dipakai dua kali").or_default() += 1;
            }
        }
        assert!(langgar.is_empty(), "{langgar:?}");
        // Pembangkit yang tidak pernah sampai ke Layak tidak membuktikan apa-apa.
        assert!(jumlah_layak.iter().all(|&n| n > 20), "{jumlah_layak:?}");
    }
}
