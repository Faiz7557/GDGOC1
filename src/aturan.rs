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

fn pungutan(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    let jendela = ymd(2026, 8, 1)..=ymd(2026, 8, 5);
    kolom(d, PPH).filter(move |a| a.jumlah < NOL && a.tanggal.is_some_and(|t| jendela.contains(&t)))
}

fn pengembalian_pph(d: &DataPesanan) -> impl Iterator<Item = &Angka> {
    let mulai = ymd(2026, 8, 6);
    let kolom_pph = mulai..=ymd(2026, 9, 30);
    let penyesuaian = d.penyesuaian.iter().filter(move |a| {
        a.jumlah > NOL && teks(a).contains("pph") && a.tanggal.is_some_and(|t| t >= mulai)
    });
    penyesuaian.chain(
        kolom(d, PPH)
            .filter(move |a| a.jumlah > NOL && a.tanggal.is_some_and(|t| kolom_pph.contains(&t))),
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

enum Berlaku<'a> {
    Kosong,
    TidakJelas,
    Ditolak,
    /// Persetujuan pada tanggal terbaru.
    Disetujui(Vec<&'a Keputusan>),
}

/// Keputusan di luar pasangan yang ditanyakan (keberatan, minta bukti, bukan keputusan)
/// tidak pernah mengubah hasil banding atau klaim.
fn berlaku(d: &DataPesanan, setuju: JenisKeputusan, tolak: JenisKeputusan) -> Berlaku<'_> {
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
        Berlaku::Disetujui(hari)
    }
}

/// Putusan satu jenis dengan kredit yang tersedia baginya, beserta kredit yang ia pakai.
/// Potongan yang ternyata sah tidak memakai kredit, supaya kreditnya turun ke jenis berikutnya.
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
                Berlaku::Disetujui(_) if sisa <= NOL => sudah,
                Berlaku::Disetujui(setuju) => {
                    match setuju.iter().filter_map(|k| k.janji_sampai).max() {
                        Some(sampai) if hari_ini <= sampai => Putusan::Tunggu {
                            nominal: sisa,
                            sampai,
                        },
                        _ => layak(sisa, Jalur::KeberatanPasal14, None),
                    }
                }
            };
            (putusan, pakai)
        }
        Jenis::PesananGagal => {
            let dana = -jumlah(kolom(d, DANA_KEMBALI));
            let penuh = dana > NOL && dana >= jumlah(kolom(d, "Harga Produk"));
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
            let nominal = d
                .keputusan
                .iter()
                .filter(|k| k.jenis == KlaimDisetujui)
                .filter_map(|k| Some((k.tanggal, k.nominal?)))
                .max_by_key(|&(tanggal, n)| (tanggal, -n))
                .map(|(_, n)| n);
            // Kompensasi negatif tidak boleh memperbesar tagihan.
            let tagihan = nominal.map(|n| n - jumlah(kolom(d, KOMPENSASI)).max(NOL));
            let pakai = tagihan.map_or(NOL, |t| kredit.min(t.max(NOL)));
            let sisa = tagihan.map(|t| t - pakai);
            let putusan = match (status, sisa) {
                (Berlaku::Disetujui(_), None) => tahan(None, Butuh::Nominal, None),
                (Berlaku::Disetujui(_), Some(sisa)) if sisa <= NOL => sudah,
                (Berlaku::Disetujui(setuju), Some(sisa)) => {
                    // 14 hari kerja adalah kebijakan aplikasi, bukan aturan Shopee.
                    let sampai = setuju
                        .iter()
                        .map(|k| {
                            k.janji_sampai
                                .unwrap_or_else(|| tambah_hari_kerja(k.tanggal, 14))
                        })
                        .max();
                    match sampai {
                        Some(sampai) if hari_ini <= sampai => Putusan::Tunggu {
                            nominal: sisa,
                            sampai,
                        },
                        _ => layak(sisa, Jalur::TagihJanji, None),
                    }
                }
                _ => tahan(sisa, Butuh::ArtiPesan, None),
            };
            (putusan, pakai)
        }
        Jenis::PphAgustus => {
            let dipungut = -jumlah(pungutan(d));
            let batas = ymd(2026, 9, 30);
            let sisa = dipungut - jumlah(pengembalian_pph(d));
            let putusan = if hari_ini <= batas {
                Putusan::Tunggu {
                    nominal: dipungut,
                    sampai: batas,
                }
            } else if !tercakup(&d.cakupan, ymd(2026, 8, 1), batas) {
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
            let tenggat = d.dibuat.map(|t| t + TimeDelta::days(30));
            let putusan = match tenggat {
                _ if sisa <= NOL => sudah,
                None => tahan(Some(sisa), Butuh::CekLaporan, None),
                Some(t) if hari_ini > t && !d.jawaban.tetap_ajukan => {
                    tahan(Some(sisa), Butuh::PilihanLewatTenggat, None)
                }
                Some(t) if hari_ini > t => layak(sisa, Jalur::KeberatanPasal14, None),
                Some(_) if !d.ada_foto_timbangan => {
                    tahan(Some(sisa), Butuh::FotoTimbangan, tenggat)
                }
                Some(_) => layak(sisa, Jalur::KlaimOngkir, tenggat),
            };
            (putusan, pakai)
        }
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
    let mut sisa_kredit = jumlah(kredit(d));
    for &dulu in URUTAN.iter().take_while(|&&j| j != jenis) {
        if ada_kasus(dulu, d) {
            sisa_kredit = sisa_kredit - nilai(dulu, d, hari_ini, sisa_kredit).1;
        }
    }
    Hasil {
        putusan: nilai(jenis, d, hari_ini, sisa_kredit).0,
        bukti,
    }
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
        fn klaim(mut self, tanggal: &str, n: i64, janji: &str) -> Self {
            self = self.putusan(tanggal, KlaimDisetujui);
            let k = self.keputusan.last_mut().unwrap();
            k.nominal = Some(Rupiah(n));
            k.janji_sampai = Some(t(janji));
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
        kosong().potong("Ongkos Kirim Pengembalian Barang", -n)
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
            .putusan("2026-12-12", BandingDisetujui);
        assert_eq!(dugaan(&d), vec![BandingMenang]);
        assert_eq!(p(BandingMenang, &d), keberatan(25_000));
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
        // Sebelum 6 Agustus atau kolom sesudah September bukan pengembalian.
        let d = pph()
            .sesuai("Pengembalian", "pungutan pph", 22_500, "2026-10-20")
            .sesuai("Pengembalian PPh 22", "", 1_000, "2026-08-05")
            .potong_pada("PPh 22", 1_000, "2026-10-01");
        assert_eq!(dugaan(&d), vec![PphAgustus]);
        assert_eq!(p(PphAgustus, &d), layak(15_000, Jalur::TagihJanji));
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
    fn keputusan_bertentangan_di_hari_sama() {
        let d = retur(24_000)
            .putusan("2026-12-14", BandingDisetujui)
            .putusan("2026-12-14", BandingDitolak);
        assert_eq!(p(BandingMenang, &d), tahan(Some(24_000), Butuh::ArtiPesan));
        let d = kosong()
            .klaim("2026-12-14", 1_000, "2026-12-17")
            .putusan("2026-12-14", KlaimDitolak);
        assert_eq!(p(KlaimBelumCair, &d), tahan(Some(1_000), Butuh::ArtiPesan));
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
            let terduga = dugaan(&d);
            for (j, jenis) in SEMUA.into_iter().enumerate() {
                let h = periksa(jenis, &d, hari);
                if terduga.contains(&jenis) {
                    assert_ne!(h.putusan, tolak(TidakAdaPotongan), "data {i}");
                }
                let Layak { nominal, .. } = h.putusan else {
                    continue;
                };
                jumlah_layak[j] += 1;
                let paling = match jenis {
                    BandingMenang => {
                        (-kurang(&NAMA[..2])).max(0)
                            - d.penyesuaian
                                .iter()
                                .filter(|a| a.nama == NAMA[0] || a.nama == NAMA[8])
                                .map(|a| a.jumlah.0.min(0))
                                .sum::<i64>()
                    }
                    PesananGagal => -kurang(&NAMA[2..4]),
                    KlaimBelumCair => d
                        .keputusan
                        .iter()
                        .filter_map(|k| k.nominal)
                        .map(|n| n.0)
                        .max()
                        .unwrap_or(0),
                    PphAgustus => d
                        .komponen
                        .iter()
                        .filter(|a| a.nama == "PPh 22")
                        .map(|a| -a.jumlah.0.min(0))
                        .sum(),
                    SelisihOngkir => d.selisih.as_ref().map_or(0, |s| s.aktual.0 - s.estimasi.0),
                };
                assert!(
                    nominal.0 > 0 && nominal.0 <= paling,
                    "data {i} {jenis:?} {nominal:?} > {paling}"
                );
            }
        }
        // Pembangkit yang tidak pernah sampai ke Layak tidak membuktikan apa-apa.
        assert!(jumlah_layak.iter().all(|&n| n > 20), "{jumlah_layak:?}");
    }
}
