//! Surat dan gerbang persetujuan (TRD bagian 10). Tidak ada surat terkirim tanpa izin penjual
//! atas isi yang persis sama: izin hanya lahir di `setujui`, dan `kirim` menuntutnya.

use crate::{
    aturan::Jenis,
    dasar::{self, PASAL_14},
    db,
    db::kasus::{Isi, Kasus},
    galat::Galat,
    kalender::tambah_hari_kerja,
    kasus::{self, Pelaku, Status},
    rute::{
        kasus::tanggal,
        ruang::{Mode, Ruang},
    },
    uang::Rupiah,
};
use chrono::NaiveDate;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

pub use crate::db::surat::Surat;

pub const MAKS_NARASI: usize = 4000;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Penulis {
    Ai,
    Templat,
    Penjual,
}

impl Penulis {
    fn nama(self) -> &'static str {
        match self {
            Penulis::Ai => "ai",
            Penulis::Templat => "templat",
            Penulis::Penjual => "penjual",
        }
    }

    fn pelaku(self) -> Pelaku {
        match self {
            Penulis::Penjual => Pelaku::Penjual,
            _ => Pelaku::Agen,
        }
    }
}

pub struct Kiriman {
    pub tanggal: NaiveDate,
    pub batas_tanggapan: NaiveDate,
}

pub fn cara(mode: Mode) -> &'static str {
    match mode {
        Mode::Contoh => "platform_tiruan",
        _ => "sendiri",
    }
}

pub fn templat(jenis: Jenis) -> &'static str {
    match jenis {
        Jenis::BandingMenang => {
            "Banding kami atas pengembalian ini sudah disetujui platform, tetapi ongkos kirim \
             pengembaliannya masih dipotong dari penghasilan toko. Mohon potongan tersebut \
             ditinjau dan dikembalikan. Terima kasih."
        }
        Jenis::PesananGagal => {
            "Pesanan ini tidak berhasil, tetapi biaya platformnya masih dipotong dari penghasilan \
             toko. Mohon biaya tersebut ditinjau dan dikembalikan. Terima kasih."
        }
        Jenis::KlaimBelumCair => {
            "Klaim kami sudah disetujui lewat pesan dari platform. Mohon dana klaim yang tersisa \
             dicairkan sesuai persetujuan tersebut. Terima kasih."
        }
        Jenis::PphAgustus => {
            "Toko kami terkena pungutan PPh pada awal Agustus yang dijanjikan akan dikembalikan. \
             Mohon sisanya dikembalikan ke penghasilan toko. Terima kasih."
        }
        Jenis::SelisihOngkir => {
            "Ongkos kirim yang dipotong lebih besar daripada perkiraan saat pesanan dibuat. Mohon \
             berat paket diperiksa ulang dan selisihnya dikembalikan. Terima kasih."
        }
    }
}

fn kata(teks: &str) -> impl Iterator<Item = String> {
    teks.split(|c: char| !c.is_alphabetic())
        .filter(|k| !k.is_empty())
        .map(str::to_lowercase)
}

/// Kenapa teks dari AI atau penjual ditolak.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum Cela {
    Angka,
    Karakter(char),
    Janji,
    Ancaman,
}

// ponytail: daftar akar kata, bukan pemahaman kalimat; ditolak bila ragu.
// Penjual melihat seluruh isi sebelum menyetujui.
pub(crate) fn saring(teks: &str) -> Option<Cela> {
    // R48: tanda baca yang diketikkan sendiri oleh ponsel; yang disimpan tetap aslinya.
    let teks = &teks
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"")
        .replace(['\u{2013}', '\u{2014}'], "-")
        .replace('\u{2026}', "...");
    // Angka hanya boleh datang dari database, juga yang ditulis dengan kata.
    const BILANGAN: [&str; 9] = [
        "juta", "ribu", "ratus", "puluh", "belas", "miliar", "milyar", "triliun", "rupiah",
    ];
    const ANCAMAN: [&str; 13] = [
        "polisi",
        "somasi",
        "gugat",
        "untut",
        "pengadilan",
        "pidana",
        "penjara",
        "pengacara",
        "bpsk",
        "ylki",
        "mediasi",
        "viral",
        "ancam",
    ];
    // Akarnya diuji juga tanpa tanda hubung, supaya "ju-ta" tidak lolos.
    let mut kata_kata: Vec<String> = kata(teks).collect();
    kata_kata.extend(kata(&teks.replace('-', "")));
    let memuat = |akar: &[&str]| kata_kata.iter().any(|k| akar.iter().any(|a| k.contains(a)));
    // "distribusi" dan "atribut" bukan bilangan.
    let bilangan = kata_kata.iter().any(|k| {
        let k = ["distribu", "kontribu", "retribu", "atribut"]
            .iter()
            .fold(k.clone(), |k, bukan| k.replace(bukan, " "));
        BILANGAN.iter().any(|a| k.contains(a))
    });
    // "Lapor" biasa itu keberatan; ancaman bila tujuannya pihak luar.
    const AMAN: [&str; 13] = [
        "layanan", "platform", "shopee", "penjual", "kami", "tim", "pembeli", "gudang", "alamat",
        "seller", "pusat", "bagian", "customer",
    ];
    let luar = |k: &String| {
        k.contains("kementerian")
            || k.contains("ombudsman")
            || ["media", "medianya", "polisi"].contains(&k.as_str())
    };
    let diadukan = teks.split(['.', '!', '?', ';']).any(|kalimat| {
        let k: Vec<String> = kata(kalimat).collect();
        k.iter().enumerate().any(|(i, verba)| {
            // Hanya kata kerja tanpa objek yang memakai "pada" untuk tujuannya.
            let tanpa_objek = verba.ends_with("lapor") || verba == "mengadu";
            let lapor = tanpa_objek
                || verba == "laporan"
                || ["laporkan", "adukan", "sebarkan", "nyebarkan"]
                    .iter()
                    .any(|a| verba.ends_with(a));
            let sisa = &k[i + 1..];
            let ke = sisa.iter().position(|k| k == "ke" || k == "kepada");
            // "lapor pada kesempatan ini" bukan tujuan, jadi "pada" hanya dinilai dari isinya.
            let pada = ke.is_none() && tanpa_objek && sisa.first().is_some_and(|k| k == "pada");
            let Some(j) = ke.or(pada.then_some(0)).filter(|_| lapor) else {
                return false;
            };
            let tujuan = &sisa[j + 1..];
            tujuan.iter().any(|k| luar(k) || pada && k == "lembaga")
                // "laporan" itu kata benda; tujuannya hanya dinilai bila jelas pihak luar.
                || !pada
                    && verba != "laporan"
                    && tujuan
                        .iter()
                        .find(|k| *k != "pihak")
                        .is_some_and(|t| !AMAN.contains(&t.as_str()))
        })
    }) || kata_kata
        .windows(2)
        .any(|w| (w[0] == "jalur" || w[0] == "langkah") && w[1] == "hukum");
    // "ju.ta" dan "R.p": tanda baca selain tanda hubung di tengah kata.
    let huruf: Vec<char> = teks.chars().collect();
    let terpecah = huruf.windows(3).find_map(|w| {
        (w[0].is_alphabetic()
            && w[2].is_alphabetic()
            && !(w[1].is_alphanumeric() || w[1].is_whitespace() || w[1] == '-'))
            .then_some(w[1])
    });
    // Daftar putih, supaya huruf kembaran dan karakter tak terlihat tidak bisa menyelinap.
    let asing =
        |c: char| !(c.is_ascii_alphabetic() || c.is_whitespace() || ".,;:?!()'\"/-".contains(c));
    if teks.chars().any(char::is_numeric)
        || bilangan
        || kata_kata
            .iter()
            .any(|k| ["rp", "idr", "jt", "rb"].contains(&k.as_str()))
    {
        Some(Cela::Angka)
    } else if let Some(c) = teks.chars().find(|&c| asing(c)).or(terpecah) {
        Some(Cela::Karakter(c))
    } else if memuat(&["jamin"])
        || kata_kata
            .iter()
            // "memastikan" itu memeriksa, bukan menjanjikan.
            .any(|k| k.contains("pasti") && !["memastikan", "pastikan"].contains(&k.as_str()))
    {
        Some(Cela::Janji)
    } else if diadukan || memuat(&ANCAMAN) {
        Some(Cela::Ancaman)
    } else {
        None
    }
}

/// Sebab yang menunjuk tandanya. Teks tetap (bukan `format!`) karena `Galat` membawa `&'static str`.
pub(crate) fn sebut_tanda(c: char) -> &'static str {
    macro_rules! sebut {
        ($($t:literal)*) => {
            match c {
                $($t => concat!(
                    "Ada tanda ", $t, " yang bermasalah. Hapus, atau beri spasi sesudahnya."
                ),)*
                _ => "Ada emoji atau huruf asing. Pakai huruf dan tanda baca biasa.",
            }
        };
    }
    sebut!('.' ',' ';' ':' '?' '!' '(' ')' '\'' '"' '/' '%' '&' '+' '=' '#' '@' '*' '_' '[' ']'
        '{' '}' '<' '>' '|' '\\' '^' '~' '`' '$')
}

/// Nomor pesanan kasus ini sendiri boleh disebut; angka lain, termasuk nomor lain, tidak.
/// `Some`: sebab penolakan, ditulis untuk penjual.
fn tolak_narasi(teks: &str, nomor: Option<&str>) -> Option<&'static str> {
    // Hanya kata yang persis sama: "SIM-1001ABC" bukan nomor kasus ini.
    let bagian = |c: char| c.is_alphanumeric() || c == '-';
    let sisa: String = teks
        .split_inclusive(|c| !bagian(c))
        .map(|p| {
            let inti = p.trim_end_matches(|c| !bagian(c)).trim_matches('-');
            if Some(inti) == nomor {
                p.replacen(inti, " ", 1)
            } else {
                p.to_string()
            }
        })
        .collect();
    if teks.is_empty() || teks.chars().count() > MAKS_NARASI {
        return Some("Isi narasinya, jangan terlalu panjang.");
    }
    Some(match saring(&sisa)? {
        Cela::Angka => "Hapus angka dan nominal. Nominal sudah ditulis otomatis.",
        Cela::Karakter(c) => sebut_tanda(c),
        Cela::Janji => "Hapus kalimat yang menjanjikan atau memastikan hasil.",
        Cela::Ancaman => "Hapus ancaman. Cukup minta diperiksa dan dikembalikan.",
    })
}

/// Teks dari berkas atau pesan dijadikan satu baris, supaya tidak bisa menyaru bagian surat.
fn rapikan(teks: &str) -> String {
    let tak_terlihat = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
                | '\u{e0000}'..='\u{e007f}')
    };
    let kata: Vec<String> = teks
        .split_whitespace()
        .map(|k| k.chars().filter(|&c| !tak_terlihat(c)).collect())
        .collect();
    kata.join(" ")
}

fn kutipan(teks: &str) -> String {
    let mut t = rapikan(teks).replace('"', "'");
    if let Some((batas, _)) = t.char_indices().nth(300) {
        t.truncate(batas);
        t.push('\u{2026}');
    }
    t
}

/// Ringkasan, bukan bunyi naskahnya (R25).
const RINGKASAN_SENGKETA: &str = "\
Pasal 10: platform wajib menyediakan layanan pengaduan dan mekanisme penyelesaian sengketa bagi \
pedagang, dengan lebih dari satu kanal elektronik aktif, waktu tanggap yang diumumkan dan \
dipatuhi, serta dokumentasi pengaduan.
Pasal 11: sengketa diutamakan selesai lewat musyawarah untuk mufakat; bila tidak tercapai, lewat \
mekanisme sesuai peraturan perundang-undangan.
Pasal 14: biaya diberitahukan transparan dan perubahannya harus disetujui pedagang. Pedagang \
berhak mengajukan keberatan tertulis atas perubahan sepihak, pengenaan biaya, penalti, atau hal \
yang tidak disepakati. Platform wajib menanggapi paling lambat 14 hari kerja; bila tidak, \
keberatan dianggap diterima secara administratif dan dapat dipakai sebagai dasar upaya \
penyelesaian sengketa.";

/// Berkas teks untuk penjual (TRD 6.7), beserta nama berkasnya. `TidakAda` sebelum platform
/// pernah diam atau menolak.
pub async fn berkas_sengketa(
    tx: &mut PgConnection,
    ruang: &Ruang,
    kasus_id: Uuid,
) -> Result<(String, String), Galat> {
    let ruang_id = ruang.id;
    let rincian = db::kasus::rincian(tx, ruang_id, kasus_id).await?;
    let riwayat = rincian["riwayat"].as_array().ok_or(Galat::Gangguan)?;
    if !riwayat
        .iter()
        .any(|r| r["ke"] == "tanpa_jawaban" || r["ke"] == "ditolak_platform")
    {
        return Err(Galat::TidakAda);
    }
    let nomor = rincian["nomor_pesanan"].as_str();
    let mut kejadian = db::surat::kejadian(tx, ruang_id, kasus_id).await?;
    let k = db::kasus::satu(tx, ruang_id, kasus_id).await?;
    let semua = db::kasus::semua(tx, ruang_id).await?;
    let (pesanan, toko) = db::kasus::muat(tx, ruang_id, k.pesanan_id, &semua).await?;
    let data = k.pesanan_id.and_then(|p| pesanan.get(&p)).unwrap_or(&toko);
    let jenis = kasus::jenis_dari(&k.jenis)?;
    for u in kasus::uang_masuk(tx, ruang, jenis, data).await? {
        let mut apa = format!(
            "Uang masuk {} ({}, sheet {}, baris {})",
            Rupiah(u.jumlah),
            rapikan(&u.laporan),
            rapikan(&u.sheet),
            u.baris
        );
        if let Some(c) = u.catatan {
            apa = format!("{apa}, {c}");
        }
        // Tanpa tanggal di laporan: diletakkan di akhir urutan.
        kejadian.push((u.tanggal.unwrap_or(NaiveDate::MAX), apa, None));
    }
    kejadian.sort_by_key(|k| k.0);
    let sisa = sisa(tx, ruang, &k).await?.map_or_else(
        || "belum bisa dihitung, periksa laporan".into(),
        |n| n.to_string(),
    );
    let surat = db::surat::terkirim(tx, ruang_id, kasus_id).await?;

    let mut isi = format!(
        "Berkas sengketa, {}\nSisa tagihan saat ini: {sisa}\n\nUrutan kejadian\n",
        nomor.map_or_else(|| "PPh 22 Agustus 2026".into(), |n| format!("pesanan {n}"))
    );
    for (hari, apa, teks) in kejadian {
        let teks = teks.map_or_else(String::new, |t| format!(": \"{}\"", kutipan(&t)));
        let hari = if hari == NaiveDate::MAX {
            "Tanggal tidak tertulis".into()
        } else {
            tanggal(&hari.to_string())
        };
        isi += &format!("- {hari} - {apa}{teks}\n");
    }
    isi += "\nSurat yang dikirim\n";
    for s in surat {
        isi += &format!("\n{s}");
    }
    isi += "\nDaftar bukti\n";
    for b in rincian["bukti"].as_array().ok_or(Galat::Gangguan)? {
        let teks = |nama: &str| rapikan(b[nama].as_str().unwrap_or(""));
        isi += &match b["jenis"].as_str() {
            Some("laporan") => format!(
                "- {}, sheet {}, baris {}: {} {}\n",
                teks("laporan"),
                teks("sheet"),
                b["baris"],
                teks("kolom"),
                Rupiah(b["rupiah"].as_i64().unwrap_or(0)),
            ),
            Some("pesan") => format!(
                "- Pesan platform tanggal {}: \"{}\"\n",
                tanggal(&teks("tanggal")),
                kutipan(&teks("kutipan"))
            ),
            _ => format!("- Foto tersimpan di aplikasi ({})\n", teks("foto")),
        };
    }
    isi += &format!(
        "\nRingkasan isi pasal Permendag 19/2026 (bukan bunyi naskah, dicek {})\n{}\n{}\n",
        tanggal(PASAL_14.dicek),
        RINGKASAN_SENGKETA,
        PASAL_14.tautan.unwrap_or("")
    );
    // Nomor pesanan dibatasi huruf, angka, dan tanda hubung oleh database.
    let nama = format!("berkas-sengketa-{}.txt", nomor.unwrap_or("pph-agustus"));
    Ok((nama, isi))
}

/// SHA-256 atas tiap bagian yang diawali panjangnya, supaya batas antarbagian tidak bisa digeser.
pub fn sidik(kasus_id: Uuid, versi: i16, cara: &str, nominal: Rupiah, isi: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    for bagian in [
        &kasus_id.as_bytes()[..],
        &versi.to_be_bytes(),
        cara.as_bytes(),
        &nominal.0.to_be_bytes(),
        isi.as_bytes(),
    ] {
        h.update((bagian.len() as u64).to_be_bytes());
        h.update(bagian);
    }
    h.finalize().into()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Semua jalan masuk di modul ini mengunci ruang dulu, jadi pemeriksaan dan penulisannya utuh.
async fn terkunci(tx: &mut PgConnection, ruang: &Ruang) -> Result<Ruang, Galat> {
    let hari_ini = db::laporan::kunci(tx, ruang.id).await?.1;
    Ok(Ruang { hari_ini, ..*ruang })
}

struct Kini {
    isi: Isi,
    belum_masuk: bool,
    laporan_sampai: Option<NaiveDate>,
    /// Sebagian uangnya sudah kembali; yang diminta hanya sisanya.
    sebagian: bool,
}

/// Putusan mesin aturan saat ini atas satu kasus, dan data yang dipakainya.
async fn putusan(tx: &mut PgConnection, ruang: &Ruang, k: &Kasus) -> Result<Kini, Galat> {
    let semua = db::kasus::semua(tx, ruang.id).await?;
    let (pesanan, toko) = db::kasus::muat(tx, ruang.id, k.pesanan_id, &semua).await?;
    let data = k.pesanan_id.and_then(|p| pesanan.get(&p)).unwrap_or(&toko);
    let kiriman = db::kasus::kiriman(tx, ruang.id).await?;
    let data = &kasus::tanpa_balasan(data, kiriman.get(&k.id));
    let jenis = kasus::jenis_dari(&k.jenis)?;
    let nilai = |d| kasus::isi_dari(crate::aturan::periksa(jenis, d, ruang.hari_ini).putusan);
    let isi = nilai(data);

    let mut tanpa_kredit = data.clone();
    tanpa_kredit.penyesuaian.retain(|a| a.jumlah.0 < 0);
    tanpa_kredit.komponen.retain(|a| {
        let kredit = ["Kompensasi", "PPh 22"]
            .iter()
            .any(|n| a.nama.eq_ignore_ascii_case(n));
        a.jumlah.0 < 0 || !kredit
    });
    Ok(Kini {
        sebagian: nilai(&tanpa_kredit).nominal > isi.nominal,
        belum_masuk: data.jawaban.belum_masuk,
        laporan_sampai: data.cakupan.iter().map(|c| c.1).max(),
        isi,
    })
}

/// Tagihan yang masih tersisa menurut laporan terbaru. `None`: mesin aturan tidak bisa
/// menghitungnya; nominal kasus yang beku sejak surat dikirim bukan penggantinya.
pub(crate) async fn sisa(
    tx: &mut PgConnection,
    ruang: &Ruang,
    k: &Kasus,
) -> Result<Option<Rupiah>, Galat> {
    let isi = putusan(tx, ruang, k).await?.isi;
    Ok(match isi.alasan.as_deref() {
        Some("sudah_dikembalikan") => Some(Rupiah(0)),
        _ => isi.nominal.map(Rupiah),
    })
}

/// Isi surat dari data saat ini. Hanya narasi yang datang dari luar.
async fn rakit(
    tx: &mut PgConnection,
    ruang: &Ruang,
    k: &Kasus,
    narasi: &str,
) -> Result<(String, String, Rupiah), Galat> {
    let kini = putusan(tx, ruang, k).await?;
    let (belum_masuk, sampai) = (kini.belum_masuk, kini.laporan_sampai);
    let baru = kini.isi;
    let (Some(nominal), Some(jalur), "siap") = (baru.nominal, baru.jalur, baru.status.as_str())
    else {
        return Err(Galat::StatusTidakSah);
    };
    let nominal = Rupiah(nominal);
    let jenis = kasus::jenis_dari(&k.jenis)?;
    let rincian = db::kasus::rincian(tx, ruang.id, k.id).await?;
    let teks = |v: &Value| v.as_str().unwrap_or("").to_string();
    let tgl = |v: &Value| tanggal(v.as_str().unwrap_or(""));

    let tujuan = match ruang.mode {
        Mode::Contoh => "Platform tiruan",
        _ => "Layanan penjual Shopee",
    };
    let hal = match jalur.as_str() {
        "keberatan_pasal_14" => "Keberatan atas potongan",
        "tagih_janji" => "Penagihan dana yang dijanjikan",
        _ => "Klaim selisih ongkos kirim",
    };
    let objek = match rincian["nomor_pesanan"].as_str() {
        Some(nomor) => format!("pesanan {nomor}"),
        None => "PPh 22 Agustus 2026".into(),
    };
    let mut isi = format!("Kepada: {tujuan}\nPerihal: {hal}, {objek}\n");
    let lama = db::surat::dikirim_pada(tx, ruang.id, k.id).await?;
    if let Some(t) = lama {
        isi += &format!(
            "Surat lanjutan dari surat tanggal {}.\n",
            tanggal(&t.to_string())
        );
    }
    isi += &format!("\n{narasi}\n\nDiminta kembali: {nominal}\n");

    let kosong = vec![];
    // Pesan yang dikutip hanya persetujuan yang mendasari tagihannya.
    let bukti = rincian["bukti"]
        .as_array()
        .unwrap_or(&kosong)
        .iter()
        .filter(|b| {
            b["jenis"] != "pesan"
                || b["arti"]
                    .as_str()
                    .is_some_and(|a| a.ends_with("_disetujui"))
        });
    let (laporan, lain): (Vec<&Value>, Vec<&Value>) = bukti.partition(|b| b["jenis"] == "laporan");
    if !laporan.is_empty() {
        isi += "\nRincian dari laporan:\n";
    }
    for b in laporan {
        isi += &format!(
            "- {}, sheet {}, baris {}: {} {}\n",
            rapikan(&teks(&b["laporan"])),
            rapikan(&teks(&b["sheet"])),
            b["baris"],
            rapikan(&teks(&b["kolom"])),
            Rupiah(b["rupiah"].as_i64().unwrap_or(0)),
        );
    }
    if !lain.is_empty() {
        isi += "\nDaftar bukti:\n";
    }
    for b in lain {
        if b["jenis"] == "pesan" {
            isi += &format!(
                "- Pesan platform tanggal {}: \"{}\"\n",
                tgl(&b["tanggal"]),
                kutipan(&teks(&b["kutipan"]))
            );
        } else if b["foto"] == "foto_timbangan" {
            isi += "- Foto paket di atas timbangan\n";
        } else {
            isi += "- Foto pendukung\n";
        }
    }

    // R31: "belum masuk" hanya boleh dikatakan dengan dasarnya.
    let belum = if jalur == "tagih_janji" {
        "belum masuk"
    } else {
        "belum dikembalikan"
    };
    let apa = match (kini.sebagian, jalur.as_str()) {
        (true, _) => format!("sisa {nominal} {belum}"),
        (false, "tagih_janji") => format!("dana ini {belum}"),
        (false, _) => format!("potongan ini {belum}"),
    };
    if belum_masuk && matches!(jenis, Jenis::KlaimBelumCair | Jenis::BandingMenang) {
        isi += &format!("\nMenurut keterangan penjual, {apa}.\n");
    } else if let Some(t) = sampai {
        isi += &format!(
            "\nMenurut laporan sampai tanggal {}, {apa}.\n",
            tanggal(&t.to_string())
        );
    }

    isi += "\nDasar:\n";
    let keberatan = jalur == "keberatan_pasal_14";
    // Batas 30 hari klaim ongkir justru sudah lewat di jalur keberatan.
    if !(keberatan && jenis == Jenis::SelisihOngkir) {
        let d = dasar::untuk(jenis);
        isi += &format!(
            "- {} ({}, dicek {}) {}\n",
            d.teks,
            d.sumber,
            tanggal(d.dicek),
            d.tautan.unwrap_or("")
        );
    }
    if keberatan {
        isi += &format!(
            "- Ringkasan isi pasal: {} (dicek {}) {}\n",
            PASAL_14.teks,
            tanggal(PASAL_14.dicek),
            PASAL_14.tautan.unwrap_or("")
        );
    }
    let jenis_surat = if lama.is_some() {
        "lanjutan"
    } else {
        "pertama"
    };
    Ok((jenis_surat.into(), isi, nominal))
}

fn berlaku(s: &Surat, ruang: &Ruang, kasus_id: Uuid, isi: &str, nominal: Rupiah) -> bool {
    s.sidik == sidik(kasus_id, s.versi, cara(ruang.mode), nominal, isi)
}

/// Versi baru bila isinya berbeda dari yang terakhir; surat lama tidak pernah diubah.
async fn tulis(
    tx: &mut PgConnection,
    ruang: &Ruang,
    k: &Kasus,
    narasi: &str,
    oleh: &str,
) -> Result<Surat, Galat> {
    let (jenis, isi, nominal) = rakit(tx, ruang, k, narasi).await?;
    let lama = db::surat::terakhir(tx, ruang.id, k.id).await?;
    let versi = match lama {
        Some(s) if berlaku(&s, ruang, k.id, &isi, nominal) => return Ok(s),
        Some(s) => s.versi.checked_add(1).ok_or(Galat::StatusTidakSah)?,
        None => 1,
    };
    let s = Surat {
        id: Uuid::nil(),
        versi,
        jenis,
        narasi: narasi.into(),
        sidik: sidik(k.id, versi, cara(ruang.mode), nominal, &isi).into(),
        isi,
        nominal,
        ditulis_oleh: oleh.into(),
        terkirim: false,
        disusun: ruang.hari_ini,
    };
    let id = db::surat::simpan(tx, ruang.id, k.id, &s).await?;
    Ok(Surat { id, ..s })
}

pub async fn susun(
    tx: &mut PgConnection,
    ruang: &Ruang,
    kasus_id: Uuid,
    narasi: &str,
    penulis: Penulis,
) -> Result<Surat, Galat> {
    let ruang = &terkunci(tx, ruang).await?;
    // Satu paragraf: baris baru dari luar tidak boleh menyaru bagian surat.
    let narasi = narasi.split_whitespace().collect::<Vec<_>>().join(" ");
    let narasi: String = narasi.chars().filter(|c| !c.is_control()).collect();
    let narasi = narasi.as_str();
    db::kasus::satu(tx, ruang.id, kasus_id).await?;
    let nomor = db::surat::sebutan(tx, ruang.id, &[kasus_id]).await?;
    if let Some(sebab) = tolak_narasi(narasi, nomor.first().map(String::as_str)) {
        return Err(Galat::NarasiDitolak(sebab));
    }
    kasus::sinkron(tx, ruang).await?;
    let status = db::kasus::satu(tx, ruang.id, kasus_id).await?.isi.status;
    match Status::dari(&status)? {
        Status::Siap => {}
        // Hanya suntingan penjual yang boleh mencabut izinnya sendiri.
        Status::Disetujui if penulis == Penulis::Penjual => {
            batal(tx, ruang, kasus_id, Pelaku::Penjual, "surat disunting").await?;
        }
        Status::TanpaJawaban => {
            let pelaku = penulis.pelaku();
            kasus::pindah(tx, ruang, kasus_id, Status::Siap, pelaku, "surat lanjutan").await?;
        }
        _ => return Err(Galat::StatusTidakSah),
    }
    // Sekali lagi, supaya bukti kasus yang baru menjadi siap ikut disamakan.
    kasus::sinkron(tx, ruang).await?;
    let k = db::kasus::satu(tx, ruang.id, kasus_id).await?;
    if k.isi.status != "siap" {
        return Err(Galat::StatusTidakSah);
    }
    tulis(tx, ruang, &k, narasi, penulis.nama()).await
}

/// Data berubah sesudah surat disusun: buat versi baru dengan narasi yang sama, supaya penjual
/// meninjau isi yang benar. `false` bila kasus belum punya surat.
pub async fn segarkan(tx: &mut PgConnection, ruang: &Ruang, kasus_id: Uuid) -> Result<bool, Galat> {
    let ruang = &terkunci(tx, ruang).await?;
    let Some(s) = db::surat::terakhir(tx, ruang.id, kasus_id).await? else {
        return Ok(false);
    };
    let k = db::kasus::satu(tx, ruang.id, kasus_id).await?;
    if k.isi.status == "siap" {
        match tulis(tx, ruang, &k, &s.narasi, &s.ditulis_oleh).await {
            Ok(_) | Err(Galat::StatusTidakSah) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Narasi templat untuk kasus `siap` yang sudah disinkronkan; surat yang ada cukup disegarkan.
/// `false` bila suratnya tidak bisa disusun.
pub async fn siapkan_templat(
    tx: &mut PgConnection,
    ruang: &Ruang,
    k: &Kasus,
) -> Result<bool, Galat> {
    let (narasi, oleh) = match db::surat::terakhir(tx, ruang.id, k.id).await? {
        Some(s) => (s.narasi, s.ditulis_oleh),
        None => {
            let narasi = templat(kasus::jenis_dari(&k.jenis)?);
            (narasi.into(), Penulis::Templat.nama().into())
        }
    };
    match tulis(tx, ruang, k, &narasi, &oleh).await {
        Ok(_) => Ok(true),
        Err(Galat::StatusTidakSah) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Satu-satunya jalan lahirnya izin. Galat berarti transaksinya harus dibatalkan.
pub async fn setujui(
    tx: &mut PgConnection,
    ruang: &Ruang,
    kasus_id: Uuid,
    surat_id: Uuid,
    sidik_dilihat: &str,
) -> Result<(), Galat> {
    let ruang = &terkunci(tx, ruang).await?;
    let status = db::kasus::satu(tx, ruang.id, kasus_id).await?.isi.status;
    if matches!(status.as_str(), "disetujui" | "terkirim") {
        return Err(Galat::SudahTerkirim);
    }
    if db::jalan::sibuk(tx, ruang.id).await? {
        return Err(Galat::AgenSedangJalan);
    }
    let s = db::surat::terakhir(tx, ruang.id, kasus_id)
        .await?
        .filter(|s| s.id == surat_id && hex(&s.sidik) == sidik_dilihat)
        .ok_or(Galat::SuratBerubah)?;
    kasus::sinkron(tx, ruang).await?;
    let k = db::kasus::satu(tx, ruang.id, kasus_id).await?;
    if k.isi.status != "siap" {
        return Err(Galat::StatusTidakSah);
    }
    let (_, isi, nominal) = rakit(tx, ruang, &k, &s.narasi).await?;
    if !berlaku(&s, ruang, kasus_id, &isi, nominal) {
        return Err(Galat::SuratBerubah);
    }
    db::surat::izinkan(tx, ruang.id, &s).await?;
    let (ke, penjual) = (Status::Disetujui, Pelaku::Penjual);
    kasus::pindah(tx, ruang, kasus_id, ke, penjual, "surat disetujui").await
}

/// `StatusTidakSah`: tidak ada izin untuk dikirim. `SuratBerubah`: putusannya sudah lain.
pub async fn kirim(
    tx: &mut PgConnection,
    ruang: &Ruang,
    kasus_id: Uuid,
    cara_kirim: &str,
    tanggal_kirim: NaiveDate,
) -> Result<Kiriman, Galat> {
    let ruang = &terkunci(tx, ruang).await?;
    let k = db::kasus::satu(tx, ruang.id, kasus_id).await?;
    if k.isi.status == "terkirim" {
        return Err(Galat::SudahTerkirim);
    }
    if k.isi.status != "disetujui" || cara_kirim != cara(ruang.mode) {
        return Err(Galat::StatusTidakSah);
    }
    let (izin, surat_id) = db::surat::berizin(tx, ruang.id, kasus_id)
        .await?
        .ok_or(Galat::StatusTidakSah)?;
    let s = db::surat::terakhir(tx, ruang.id, kasus_id)
        .await?
        .filter(|s| s.id == surat_id)
        .ok_or(Galat::SuratBerubah)?;
    // Dirakit ulang: yang dikirim harus persis yang disetujui.
    let sama = match rakit(tx, ruang, &k, &s.narasi).await {
        Ok((_, isi, nominal)) => berlaku(&s, ruang, kasus_id, &isi, nominal),
        Err(Galat::StatusTidakSah) => false,
        Err(e) => return Err(e),
    };
    if !sama {
        return Err(Galat::SuratBerubah);
    }
    // Penjual tidak bisa mengirim surat sebelum surat itu ada, atau sebelum kiriman sebelumnya.
    let paling_awal = db::surat::dikirim_pada(tx, ruang.id, kasus_id)
        .await?
        .map_or(s.disusun, |t| t.max(s.disusun));
    if cara_kirim == "sendiri" && tanggal_kirim < paling_awal {
        return Err(Galat::MasukanSalah);
    }
    let kiriman = Kiriman {
        tanggal: tanggal_kirim,
        batas_tanggapan: tambah_hari_kerja(tanggal_kirim, 14),
    };
    db::surat::kirim(
        tx,
        ruang.id,
        (izin, surat_id),
        cara_kirim,
        kiriman.tanggal,
        kiriman.batas_tanggapan,
    )
    .await?;
    // Di ruang sendiri penjual yang mengirim; di toko contoh agennya.
    let pelaku = match ruang.mode {
        Mode::Contoh => Pelaku::Agen,
        _ => Pelaku::Penjual,
    };
    kasus::pindah(
        tx,
        ruang,
        kasus_id,
        Status::Terkirim,
        pelaku,
        "surat dikirim",
    )
    .await?;
    Ok(kiriman)
}

/// Kembali ke `siap`; izinnya terhapus lewat `kasus::pindah`.
pub async fn batal(
    tx: &mut PgConnection,
    ruang: &Ruang,
    kasus_id: Uuid,
    pelaku: Pelaku,
    sebab: &str,
) -> Result<(), Galat> {
    let status = db::kasus::satu(tx, ruang.id, kasus_id).await?.isi.status;
    match status.as_str() {
        "disetujui" => kasus::pindah(tx, ruang, kasus_id, Status::Siap, pelaku, sebab).await,
        "terkirim" => Err(Galat::SudahTerkirim),
        _ => Err(Galat::StatusTidakSah),
    }
}

#[cfg(test)]
mod uji {
    use super::*;
    use Jenis::*;

    #[test]
    fn ketikan_ponsel_dan_memastikan_diterima() {
        use super::{Cela, saring, tolak_narasi};
        for teks in [
            "Mohon ditinjau \u{201c}ongkos retur\u{201d} \u{2013} terima kasih\u{2026}",
            "Toko \u{2018}kami\u{2019} \u{2014} mohon diperiksa.",
            "Mohon bantu memastikan potongannya. Pastikan juga beratnya.",
        ] {
            assert_eq!(saring(teks), None, "{teks}");
        }
        assert_eq!(saring("Dana ini dipastikan milik kami."), Some(Cela::Janji));
        assert_eq!(
            tolak_narasi("Kembalikan 5000.", None),
            Some("Hapus angka dan nominal. Nominal sudah ditulis otomatis.")
        );
    }

    #[test]
    fn keberatan_wajar_lolos_dan_ancaman_ditolak() {
        for teks in [
            "Kami melaporkan kelebihan potongan pada pesanan ini.",
            "Kami ingin melaporkan kesalahan potongan.",
            "Mohon laporkan kembali hasilnya kepada kami.",
            "Kami sudah melapor ke layanan penjual.",
            "Paket tertahan di pusat distribusi.",
            "Kami mohon kontribusi platform.",
            "Ada selisih pada atribut berat paket.",
        ] {
            assert_eq!(saring(teks), None, "{teks}");
        }
        for teks in [
            "Kami akan laporkan ke kementerian.",
            "Kami laporkan hal ini ke kementerian.",
            "Kami adukan ke kementerian.",
            "Kami tempuh jalur hukum.",
            "Kami sebarkan ke media.",
        ] {
            assert_eq!(saring(teks), Some(Cela::Ancaman), "{teks}");
        }
    }

    #[test]
    fn tujuan_aman_dan_pihak_luar() {
        for teks in [
            "Kami melapor ke pembeli.",
            "Sudah kami laporkan ke gudang.",
            "Kami laporkan ke alamat toko.",
            "Kami laporkan ke seller support.",
            "Sudah dilaporkan ke pusat bantuan.",
            "Kami laporkan ke bagian keuangan.",
            "Kami melapor kepada customer service.",
            "Sesuai laporan, paket dikirim ke kota lain.",
            "Kami melaporkan selisih pada pesanan ini.",
            "Kami ingin lapor pada kesempatan ini.",
        ] {
            assert_eq!(saring(teks), None, "{teks}");
        }
        for teks in [
            "Kami akan menyebarkan ke media.",
            "Kami akan mengadu ke lembaga konsumen.",
            "Kami akan mengadu pada lembaga konsumen.",
            "Kami akan lapor pada lembaga konsumen.",
            "Kami siapkan laporan ke kementerian.",
            "Kami laporkan ke pusat pengaduan kementerian.",
            "Kami adukan ke bagian ombudsman.",
            "Kami laporkan ke tim media.",
            "Kami lapor ke layanan polisi.",
        ] {
            assert_eq!(saring(teks), Some(Cela::Ancaman), "{teks}");
        }
    }

    #[test]
    fn tujuan_bpsk_ylki_dan_mediasi_ditolak() {
        for teks in [
            "Kami akan bawa ke BPSK.",
            "Kami akan teruskan ke YLKI.",
            "Kami akan ajukan mediasi.",
        ] {
            assert_eq!(saring(teks), Some(Cela::Ancaman), "{teks}");
        }
    }

    #[test]
    fn sebab_menyebut_tanda_yang_bermasalah() {
        for (teks, tanda) in [
            ("Potongan % ini keliru.", "tanda %"),
            ("Mohon ditinjau.Terima kasih.", "tanda ."),
            ("Mohon ditinjau \u{1f64f}", "emoji"),
        ] {
            let sebab = tolak_narasi(teks, None).unwrap();
            assert!(sebab.contains(tanda), "{teks}: {sebab}");
        }
    }

    #[test]
    fn kata_tidak_bisa_dipecah_tanda_baca() {
        for teks in [
            "Lima ju.ta.",
            "Sebesar R.p sekian.",
            "Kami pas.ti benar.",
            "ju-ta",
            "pas-ti",
        ] {
            assert!(saring(teks).is_some(), "{teks}");
        }
        assert_eq!(saring("Barang-barang kami, mohon ditinjau (segera)."), None);
        let nomor = Some("SIM-1001");
        assert_eq!(tolak_narasi("Mohon tinjau SIM-1001.", nomor), None);
        for teks in ["Mohon tinjau SIM-1001ABC.", "Mohon tinjau XSIM-1001."] {
            assert!(tolak_narasi(teks, nomor).is_some(), "{teks}");
        }
    }

    #[test]
    fn kelima_templat_lolos_saringan() {
        for jenis in [
            BandingMenang,
            PesananGagal,
            KlaimBelumCair,
            PphAgustus,
            SelisihOngkir,
        ] {
            assert_eq!(tolak_narasi(templat(jenis), None), None, "{jenis:?}");
        }
    }
}
