//! Status kasus, perpindahan yang sah, dan sinkron dengan mesin aturan (TRD 6.7).

use crate::{
    agen::{Otak, baca::baca_aturan},
    aturan::{
        Alasan, Butuh, DataPesanan, Jalur, Jenis, JenisKeputusan, Keputusan, Putusan, Sumber,
        dugaan, periksa,
    },
    db::{
        self,
        kasus::{Isi, Kasus, baris_bukti},
    },
    galat::Galat,
    kalender::tambah_hari_kerja,
    rute::ruang::Ruang,
};
use chrono::NaiveDate;
use serde_json::Value;
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Status {
    Ditahan,
    Menunggu,
    TidakDitagih,
    Siap,
    Disetujui,
    Terkirim,
    TanpaJawaban,
    Dijanjikan,
    DitolakPlatform,
    Kembali,
    Ditutup,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Pelaku {
    Agen,
    Penjual,
    Sistem,
}

impl Pelaku {
    pub fn nama(self) -> &'static str {
        match self {
            Pelaku::Agen => "agen",
            Pelaku::Penjual => "penjual",
            Pelaku::Sistem => "sistem",
        }
    }
}

const NAMA_STATUS: [(Status, &str); 11] = [
    (Status::Ditahan, "ditahan"),
    (Status::Menunggu, "menunggu"),
    (Status::TidakDitagih, "tidak_ditagih"),
    (Status::Siap, "siap"),
    (Status::Disetujui, "disetujui"),
    (Status::Terkirim, "terkirim"),
    (Status::TanpaJawaban, "tanpa_jawaban"),
    (Status::Dijanjikan, "dijanjikan"),
    (Status::DitolakPlatform, "ditolak_platform"),
    (Status::Kembali, "kembali"),
    (Status::Ditutup, "ditutup"),
];

impl Status {
    pub fn nama(self) -> &'static str {
        NAMA_STATUS[self as usize].1
    }

    pub fn dari(nama: &str) -> Result<Status, Galat> {
        NAMA_STATUS
            .iter()
            .find(|s| s.1 == nama)
            .map(|s| s.0)
            .ok_or(Galat::Gangguan)
    }

    /// Diagram App Flow bagian 3.
    pub fn boleh_ke(self, ke: Status, pelaku: Pelaku) -> bool {
        use Status::*;
        let penjual = pelaku == Pelaku::Penjual;
        match (self, ke) {
            (Kembali | Ditutup, Ditutup) => false,
            (_, Ditutup)
            | (Siap, Disetujui | Terkirim)
            | (DitolakPlatform, Siap)
            | (Ditutup, Ditahan) => penjual,
            (Ditahan, Siap | Menunggu | TidakDitagih)
            | (Menunggu, Siap | Ditahan | TidakDitagih | Kembali)
            | (TidakDitagih, Ditahan | Menunggu | Siap)
            | (Siap, Ditahan | Menunggu | TidakDitagih)
            | (Disetujui, Siap | Terkirim)
            | (Terkirim, TanpaJawaban | Dijanjikan | DitolakPlatform | Ditahan | Kembali)
            | (TanpaJawaban, Siap | Dijanjikan | DitolakPlatform | Kembali)
            | (Dijanjikan, Kembali | Siap) => true,
            _ => false,
        }
    }
}

const NAMA_JENIS: [(Jenis, &str); 5] = [
    (Jenis::BandingMenang, "banding_menang"),
    (Jenis::PesananGagal, "pesanan_gagal"),
    (Jenis::KlaimBelumCair, "klaim_belum_cair"),
    (Jenis::PphAgustus, "pph_agustus"),
    (Jenis::SelisihOngkir, "selisih_ongkir"),
];

pub fn jenis_dari(nama: &str) -> Result<Jenis, Galat> {
    NAMA_JENIS
        .iter()
        .find(|j| j.1 == nama)
        .map(|j| j.0)
        .ok_or(Galat::Gangguan)
}

fn nama_jenis(jenis: Jenis) -> &'static str {
    NAMA_JENIS[jenis as usize].1
}

/// Kolom kasus yang lahir dari satu putusan mesin aturan.
pub(crate) fn isi_dari(putusan: Putusan) -> Isi {
    let kosong = |status: Status| Isi {
        status: status.nama().into(),
        nominal: None,
        jalur: None,
        butuh: None,
        alasan: None,
        tenggat: None,
        janji_sampai: None,
    };
    match putusan {
        Putusan::Layak {
            nominal,
            jalur,
            tenggat,
        } => Isi {
            nominal: Some(nominal.0),
            jalur: Some(
                match jalur {
                    Jalur::KeberatanPasal14 => "keberatan_pasal_14",
                    Jalur::TagihJanji => "tagih_janji",
                    Jalur::KlaimOngkir => "klaim_ongkir",
                }
                .into(),
            ),
            tenggat,
            ..kosong(Status::Siap)
        },
        Putusan::Tunggu { nominal, sampai } => Isi {
            nominal: Some(nominal.0),
            janji_sampai: Some(sampai),
            ..kosong(Status::Menunggu)
        },
        Putusan::Tahan {
            nominal,
            butuh,
            tenggat,
        } => Isi {
            nominal: nominal.map(|n| n.0),
            butuh: Some(
                match butuh {
                    Butuh::Keputusan => "keputusan",
                    Butuh::ArtiPesan => "arti_pesan",
                    Butuh::Nominal => "nominal",
                    Butuh::FotoTimbangan => "foto_timbangan",
                    Butuh::LaporanAgustusSeptember => "laporan_agustus_september",
                    Butuh::PilihanLewatTenggat => "pilihan_lewat_tenggat",
                    Butuh::CekLaporan => "cek_laporan",
                    Butuh::BuktiPlatform => "bukti_platform",
                    Butuh::LaporanPencairan => "laporan_pencairan",
                }
                .into(),
            ),
            tenggat,
            ..kosong(Status::Ditahan)
        },
        Putusan::Tolak { alasan } => Isi {
            alasan: Some(
                match alasan {
                    Alasan::SudahDikembalikan => "sudah_dikembalikan",
                    Alasan::BandingKalah => "banding_kalah",
                    Alasan::KeputusanDibatalkan => "keputusan_dibatalkan",
                    Alasan::PengembalianSebagian => "pengembalian_sebagian",
                    Alasan::PesananBerhasil => "pesanan_berhasil",
                    Alasan::TidakAdaPotongan => "tidak_ada_potongan",
                }
                .into(),
            ),
            ..kosong(Status::TidakDitagih)
        },
    }
}

/// Satu-satunya jalan mengubah status: periksa panahnya, tulis, lalu catat peristiwanya.
async fn terapkan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
    dari: Status,
    isi: &Isi,
    pelaku: Pelaku,
    sebab: &str,
) -> Result<(), Galat> {
    let ke = Status::dari(&isi.status)?;
    if dari != ke && !dari.boleh_ke(ke, pelaku) {
        return Err(Galat::StatusTidakSah);
    }
    db::kasus::ubah(tx, ruang_id, kasus_id, isi).await?;
    // Izin hanya berlaku selama kasusnya disetujui; ke mana pun selain terkirim, ia dicabut.
    if dari == Status::Disetujui && !matches!(ke, Status::Disetujui | Status::Terkirim) {
        db::surat::cabut(tx, ruang_id, kasus_id).await?;
    }
    if dari != ke {
        db::kasus::catat(
            tx,
            ruang_id,
            &[kasus_id],
            Some(dari.nama()),
            &[ke.nama()],
            pelaku.nama(),
            sebab,
        )
        .await?;
    }
    Ok(())
}

pub async fn pindah(
    tx: &mut PgConnection,
    ruang: &Ruang,
    kasus_id: Uuid,
    ke: Status,
    pelaku: Pelaku,
    sebab: &str,
) -> Result<(), Galat> {
    let kasus = db::kasus::satu(tx, ruang.id, kasus_id).await?;
    let dari = Status::dari(&kasus.isi.status)?;
    if dari == ke {
        return Err(Galat::StatusTidakSah);
    }
    let mut isi = kasus.isi;
    isi.status = ke.nama().into();
    isi.butuh = isi.butuh.filter(|_| ke == Status::Ditahan);
    isi.alasan = isi.alasan.filter(|_| ke == Status::TidakDitagih);
    // Sama dengan CHECK di tabel kasus; tanpa ini jadi 500.
    use Status::*;
    let lengkap = match ke {
        Ditahan => isi.butuh.is_some(),
        TidakDitagih => isi.alasan.is_some(),
        Menunggu => isi.janji_sampai.is_some(),
        Siap | Disetujui | Terkirim => isi.nominal.is_some_and(|n| n > 0) && isi.jalur.is_some(),
        _ => true,
    };
    if !lengkap {
        return Err(Galat::StatusTidakSah);
    }
    terapkan(tx, ruang.id, kasus_id, dari, &isi, pelaku, sebab).await
}

/// Penjual membuka lagi kasus yang ditutup; sinkron sesudahnya menentukan isinya.
pub async fn buka(
    tx: &mut PgConnection,
    ruang: &Ruang,
    kasus: Kasus,
    sebab: &str,
) -> Result<(), Galat> {
    let isi = Isi {
        status: Status::Ditahan.nama().into(),
        butuh: Some("keputusan".into()),
        alasan: None,
        ..kasus.isi
    };
    let dari = Status::Ditutup;
    terapkan(tx, ruang.id, kasus.id, dari, &isi, Pelaku::Penjual, sebab).await
}

#[derive(Debug)]
pub struct Perubahan {
    pub kasus_id: Uuid,
    /// `None` untuk kasus baru.
    pub dari: Option<Status>,
    pub ke: Status,
}

struct Konteks<'a> {
    data: &'a DataPesanan,
    putusan: Putusan,
    hari_ini: NaiveDate,
    kiriman: Option<&'a db::kasus::Terkirim>,
    /// Balasan yang boleh diterapkan. Dicocokkan lewat nomor pesanan, jadi bila dua kasusnya
    /// terkirim, hanya yang sudah dipilih penjual.
    boleh: Vec<Uuid>,
}

fn balasan(k: &Konteks) -> Option<(JenisKeputusan, NaiveDate, Option<NaiveDate>)> {
    use JenisKeputusan::{KeberatanDisetujui, KeberatanDitolak, MintaBukti};
    let kiriman = k.kiriman?;
    let cocok = || {
        k.data.keputusan.iter().filter(move |p| {
            menjawab(p, kiriman)
                && matches!(p.sumber, Sumber::Keputusan(id) if k.boleh.contains(&id))
                && matches!(p.jenis, KeberatanDisetujui | KeberatanDitolak | MintaBukti)
        })
    };
    let terbaru = cocok().map(|p| p.tanggal).max()?;
    let mut hari_itu = cocok().filter(|p| p.tanggal == terbaru);
    let satu = hari_itu.next()?;
    // Dua balasan berlawanan di hari yang sama tidak diputuskan sendiri.
    hari_itu
        .all(|p| p.jenis == satu.jenis)
        .then_some((satu.jenis, satu.tanggal, satu.janji_sampai))
}

fn menjawab(p: &Keputusan, kiriman: &db::kasus::Terkirim) -> bool {
    p.tanggal >= kiriman.tanggal
        && matches!(p.sumber, Sumber::Keputusan(id) if kiriman.sesudah.contains(&id))
}

/// Platform sudah bersuara sesudah dikirim, meski artinya belum pasti.
fn dijawab(data: &DataPesanan, kiriman: &db::kasus::Terkirim) -> bool {
    use JenisKeputusan::*;
    data.keputusan.iter().any(|p| {
        menjawab(p, kiriman)
            && matches!(
                p.jenis,
                KeberatanDisetujui | KeberatanDitolak | MintaBukti | TidakJelas
            )
    })
}

/// Satu baris tabel TRD 6.7: keadaan berikutnya, atau `None` bila kasus tidak berubah.
fn berikut(kini: &Isi, k: &Konteks) -> Result<Option<(Isi, &'static str)>, Galat> {
    use Status::*;
    let status = Status::dari(&kini.status)?;
    let dengan = |ke: Status| Isi {
        status: ke.nama().into(),
        butuh: None,
        alasan: None,
        janji_sampai: None,
        ..kini.clone()
    };
    let sudah_kembali = k.putusan
        == Putusan::Tolak {
            alasan: Alasan::SudahDikembalikan,
        };
    Ok(match status {
        Terkirim | TanpaJawaban | Dijanjikan | Menunggu if sudah_kembali => {
            Some((dengan(Kembali), "uang terlihat di laporan"))
        }
        // Menunggu jawaban penjual, bukan mesin aturan.
        Ditahan if kini.butuh.as_deref() == Some("bukti_platform") => None,
        Ditahan | Menunggu | TidakDitagih | Siap => {
            let baru = isi_dari(k.putusan);
            (baru != *kini).then_some((baru, "putusan aturan"))
        }
        Terkirim | TanpaJawaban => match balasan(k) {
            Some((JenisKeputusan::KeberatanDisetujui, tanggal, janji)) => {
                let isi = Isi {
                    janji_sampai: Some(janji.unwrap_or_else(|| tambah_hari_kerja(tanggal, 14))),
                    ..dengan(Dijanjikan)
                };
                Some((isi, "platform setuju"))
            }
            Some((JenisKeputusan::KeberatanDitolak, ..)) => {
                Some((dengan(DitolakPlatform), "platform menolak"))
            }
            Some((JenisKeputusan::MintaBukti, ..)) if status == Terkirim => {
                let isi = Isi {
                    butuh: Some("bukti_platform".into()),
                    ..dengan(Ditahan)
                };
                Some((isi, "platform meminta bukti"))
            }
            _ => k
                .kiriman
                .filter(|kiriman| {
                    status == Terkirim && k.hari_ini > kiriman.batas && !dijawab(k.data, kiriman)
                })
                .map(|_| (dengan(TanpaJawaban), "lewat batas tanggapan")),
        },
        Dijanjikan => kini
            .janji_sampai
            .filter(|&janji| k.hari_ini > janji)
            .map(|_| {
                let mut isi = dengan(Siap);
                if let Putusan::Layak { nominal, .. } = k.putusan {
                    isi.nominal = Some(nominal.0);
                }
                (isi, "janji lewat")
            }),
        Disetujui | DitolakPlatform | Kembali | Ditutup => None,
    })
}

/// Idempoten: tanpa data, jawaban, atau hari yang baru, tidak ada yang berubah.
pub async fn sinkron(tx: &mut PgConnection, ruang: &Ruang) -> Result<Vec<Perubahan>, Galat> {
    let semua = db::kasus::semua(tx, ruang.id).await?;
    let (pesanan, toko) = db::kasus::muat(tx, ruang.id, None, &semua).await?;
    let kiriman = db::kasus::kiriman(tx, ruang.id).await?;
    let mut terkirim: HashMap<Uuid, usize> = HashMap::new();
    for k in &semua {
        if matches!(k.isi.status.as_str(), "terkirim" | "tanpa_jawaban")
            && let Some(p) = k.pesanan_id
        {
            *terkirim.entry(p).or_default() += 1;
        }
    }

    let mut hasil = Vec::new();
    let (mut segar, mut bukti) = (Vec::new(), HashSet::new());
    // ponytail: kasus yang berubah ditulis satu-satu; gabungkan bila pergantian hari
    // yang mengubah ribuan kasus sekaligus terasa lambat.
    for k in &semua {
        let Kasus {
            id,
            pesanan_id,
            isi: awal,
            ..
        } = k;
        let dari = Status::dari(&awal.status)?;
        if matches!(dari, Status::Kembali | Status::Ditutup) {
            continue;
        }
        let data = pesanan_id.and_then(|p| pesanan.get(&p)).unwrap_or(&toko);
        let dikirim = kiriman.get(id);
        // Balasan atas surat yang belum jelas artinya bukan putusan banding atau klaim yang baru;
        // tanpa ini uang yang sudah masuk tidak terlihat.
        let tanpa_balasan = dikirim
            .filter(|_| matches!(dari, Status::Terkirim | Status::TanpaJawaban))
            .map(|kiriman| {
                let mut d = data.clone();
                d.keputusan
                    .retain(|p| p.jenis != JenisKeputusan::TidakJelas || !menjawab(p, kiriman));
                d
            });
        let h = periksa(
            jenis_dari(&k.jenis)?,
            tanpa_balasan.as_ref().unwrap_or(data),
            ruang.hari_ini,
        );
        let sendirian = pesanan_id.is_some_and(|p| terkirim.get(&p) == Some(&1));
        let pemilih = |b: Uuid| {
            semua
                .iter()
                .find(|x| x.pesanan_id == *pesanan_id && dipilih(x) == Some(b))
                .map(|x| x.id)
        };
        let konteks = Konteks {
            data,
            putusan: h.putusan,
            hari_ini: ruang.hari_ini,
            kiriman: dikirim,
            boleh: dikirim.map_or_else(Vec::new, |kiriman| {
                let semua = kiriman.sesudah.iter().copied();
                semua
                    .filter(|&b| pemilih(b).map_or(sendirian, |p| p == *id))
                    .collect()
            }),
        };
        let mut isi = awal.clone();
        let mut kini = dari;
        // Satu kejadian bisa membuka yang berikutnya (janji yang sudah lewat saat diterima),
        // jadi dijalankan sampai tenang.
        for _ in 0..4 {
            let Some((baru, sebab)) = berikut(&isi, &konteks)? else {
                break;
            };
            let mut sebab = sebab.to_string();
            if baru.status == Status::Kembali.nama()
                && let Some(letak) = letak_uang(tx, ruang.id, &h.bukti).await?
            {
                sebab = format!("{sebab}: {letak}");
            }
            terapkan(tx, ruang.id, *id, kini, &baru, Pelaku::Sistem, &sebab).await?;
            kini = Status::dari(&baru.status)?;
            isi = baru;
        }
        if isi != *awal {
            hasil.push(Perubahan {
                kasus_id: *id,
                dari: Some(dari),
                ke: kini,
            });
        }
        // Bukti kasus yang sudah dikirim dibekukan sampai uangnya terlihat.
        let terbuka = match kini {
            Status::Ditahan => isi.butuh.as_deref() != Some("bukti_platform"),
            Status::Menunggu | Status::TidakDitagih | Status::Siap | Status::Kembali => true,
            _ => false,
        };
        if terbuka {
            segar.push(*id);
            bukti.extend(h.bukti.into_iter().map(|s| baris_bukti(*id, s)));
        }
    }

    let ada: HashSet<(Option<Uuid>, &str)> = semua
        .iter()
        .map(|k| (k.pesanan_id, k.jenis.as_str()))
        .collect();
    let mut baru = Vec::new();
    let calon = pesanan
        .iter()
        .map(|(id, d)| (Some(*id), d))
        .chain([(None, &toko)]);
    for (pesanan_id, data) in calon {
        for jenis in dugaan(data) {
            if !ada.contains(&(pesanan_id, nama_jenis(jenis))) {
                let h = periksa(jenis, data, ruang.hari_ini);
                baru.push((pesanan_id, nama_jenis(jenis), isi_dari(h.putusan), h.bukti));
            }
        }
    }
    let id_baru = db::kasus::buat(tx, ruang.id, &baru).await?;
    let (mut ids, mut status) = (Vec::new(), Vec::new());
    for (pesanan_id, jenis, isi, sumber) in baru {
        let id = *id_baru
            .get(&(pesanan_id, jenis.to_string()))
            .ok_or(Galat::Gangguan)?;
        let ke = Status::dari(&isi.status)?;
        ids.push(id);
        status.push(ke.nama());
        hasil.push(Perubahan {
            kasus_id: id,
            dari: None,
            ke,
        });
        segar.push(id);
        bukti.extend(sumber.into_iter().map(|s| baris_bukti(id, s)));
    }
    let (sistem, sebab) = (Pelaku::Sistem.nama(), "kasus ditemukan");
    db::kasus::catat(tx, ruang.id, &ids, None, &status, sistem, sebab).await?;
    db::kasus::samakan_bukti(tx, ruang.id, &segar, bukti).await?;
    Ok(hasil)
}

fn dipilih(k: &Kasus) -> Option<Uuid> {
    let jawaban: Value = serde_json::from_str(&k.jawaban).ok()?;
    jawaban["balasan"].as_str()?.parse().ok()
}

/// Penyesuaian yang memuat uangnya, supaya riwayat kasus bisa menunjuknya.
async fn letak_uang(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    bukti: &[Sumber],
) -> Result<Option<String>, Galat> {
    let ids: Vec<i64> = bukti
        .iter()
        .filter_map(|s| match s {
            Sumber::Penyesuaian(i) => Some(*i),
            _ => None,
        })
        .collect();
    Ok(sqlx::query_scalar(
        "SELECT l.nama || ', sheet Adjustment baris ' || a.baris FROM penyesuaian a
         JOIN laporan l ON l.ruang_id = $1 AND l.id = a.laporan_id
         WHERE a.ruang_id = $1 AND a.id = ANY($2) AND a.jumlah > 0 ORDER BY a.id DESC LIMIT 1",
    )
    .bind(ruang_id)
    .bind(ids)
    .fetch_optional(tx)
    .await?)
}

/// Balasan platform yang belum bisa diterapkan ke kasus terkirim.
pub struct Menggantung {
    pub keputusan_id: Uuid,
    pub kutipan: String,
    pub tanggal: NaiveDate,
    /// `false`: artinya belum pasti. `true`: artinya jelas, tetapi kasusnya harus dipilih.
    pub pilih_kasus: bool,
}

pub async fn balasan_menggantung(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
) -> Result<Option<Menggantung>, Galat> {
    type Baris = (Uuid, String, NaiveDate, bool, bool);
    let baris: Option<Baris> = sqlx::query_as(
        "SELECT h.id, h.kutipan, h.tanggal, h.jenis = 'tidak_jelas',
           (SELECT count(*) FROM kasus x WHERE x.ruang_id = $1 AND x.pesanan_id = c.pesanan_id
             AND x.status IN ('terkirim','tanpa_jawaban')) > 1
         FROM kasus c
         JOIN pesanan p ON p.ruang_id = $1 AND p.id = c.pesanan_id
         JOIN LATERAL (SELECT k.tanggal, k.dibuat FROM kiriman k
           JOIN surat s ON s.ruang_id = $1 AND s.id = k.surat_id
           WHERE k.ruang_id = $1 AND s.kasus_id = c.id ORDER BY s.versi DESC LIMIT 1) k ON true
         JOIN keputusan h ON h.ruang_id = $1 AND h.nomor_pesanan = p.nomor AND h.aktif
           AND h.dibuat > k.dibuat AND h.tanggal >= k.tanggal
           AND h.jenis IN ('tidak_jelas','keberatan_disetujui','keberatan_ditolak','minta_bukti')
         WHERE c.ruang_id = $1 AND c.id = $2 AND c.status IN ('terkirim','tanpa_jawaban')
           AND NOT EXISTS (SELECT 1 FROM kasus x WHERE x.ruang_id = $1
             AND x.pesanan_id = c.pesanan_id AND x.jawaban->>'balasan' = h.id::text)
         ORDER BY h.tanggal DESC, h.dibuat DESC LIMIT 1",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .fetch_optional(tx)
    .await?;
    Ok(
        baris.and_then(|(keputusan_id, kutipan, tanggal, ragu, dua)| {
            (ragu || dua).then_some(Menggantung {
                keputusan_id,
                kutipan,
                tanggal,
                pilih_kasus: !ragu,
            })
        }),
    )
}

/// Membaca pesan baru dengan pola kata. Hanya untuk mode tanpa AI (R4).
async fn baca_pesan(tx: &mut PgConnection, ruang_id: Uuid) -> Result<(), Galat> {
    let pesan = db::kasus::pesan_belum_dibaca(tx, ruang_id).await?;
    if pesan.is_empty() {
        return Ok(());
    }
    let dikenal = db::kasus::nomor_ruang(tx, ruang_id).await?;
    let mut entri = Vec::new();
    for (id, teks, tanggal) in &pesan {
        entri.extend(
            baca_aturan(teks, *tanggal, &dikenal)
                .into_iter()
                .map(|e| (*id, *tanggal, e)),
        );
    }
    let dibaca: Vec<Uuid> = pesan.iter().map(|p| p.0).collect();
    db::kasus::simpan_keputusan(tx, ruang_id, &entri, &dibaca, "aturan").await
}

/// Yang dijalankan setiap ada data atau jawaban baru dan setiap `GET /ruang` (R4).
/// Pemanggil sudah memegang kunci ruang.
pub async fn segarkan(tx: &mut PgConnection, otak: &Otak, ruang: &Ruang) -> Result<(), Galat> {
    if !otak.aktif() {
        baca_pesan(tx, ruang.id).await?;
    } else if !db::kasus::ada(tx, ruang.id).await? {
        return Ok(());
    }
    sinkron(tx, ruang).await?;
    Ok(())
}
