//! Pembaca tanpa AI (AI Engineering bagian 4). Murni; yang tidak cocok menjadi `tidak_jelas`.

use crate::{aturan::JenisKeputusan, kalender::tambah_hari_kerja, uang::Rupiah};
use chrono::NaiveDate;

#[derive(Debug, Clone)]
pub struct Entri {
    pub nomor_pesanan: Option<String>,
    pub jenis: JenisKeputusan,
    pub nominal: Option<Rupiah>,
    pub janji_hari_kerja: Option<u32>,
    pub janji_sampai: Option<NaiveDate>,
    pub kutipan: String,
}

fn kalimat(teks: &str) -> Vec<&str> {
    let mut hasil = Vec::new();
    let mut awal = 0;
    for (i, c) in teks.char_indices() {
        let ujung = i + c.len_utf8();
        let putus = c == '\n'
            || (matches!(c, '.' | '!' | '?')
                && teks[ujung..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
                // "No. 123" dan "Rp. 5.000" bukan akhir kalimat.
                && !["no", "rp"].contains(&kata(&teks[awal..i]).last().map_or("", |k| k)));
        if putus {
            hasil.push(teks[awal..ujung].trim());
            awal = ujung;
        }
    }
    hasil.push(teks[awal..].trim());
    hasil.retain(|k| !k.is_empty());
    hasil
}

fn kata(teks: &str) -> Vec<String> {
    teks.split(|c: char| !c.is_alphanumeric())
        .filter(|k| !k.is_empty())
        .map(str::to_lowercase)
        .collect()
}

// ponytail: nomor resi berhuruf-angka ikut terbaca sebagai pesanan; akibatnya paling buruk
// pesan jadi `tidak_jelas`. Cocokkan ke daftar pesanan bila itu sering terjadi.
fn nomor_pesanan(teks: &str) -> Vec<&str> {
    let mut hasil: Vec<&str> = Vec::new();
    for t in teks.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        let t = t.trim_matches('-');
        if (4..=40).contains(&t.len())
            && t.bytes().any(|b| b.is_ascii_alphabetic())
            && t.bytes().filter(u8::is_ascii_digit).count() >= 3
            && !t.to_ascii_lowercase().starts_with("rp")
            && !hasil.contains(&t)
        {
            hasil.push(t);
        }
    }
    hasil
}

/// Keputusan yang disebut satu kalimat. `None`: ada kata putusan yang artinya tidak pasti.
fn putusan(kalimat: &str) -> Vec<Option<JenisKeputusan>> {
    use JenisKeputusan::*;
    let kata = kata(kalimat);
    let mut hasil = Vec::new();
    let mut pokok = "";
    for (i, k) in kata.iter().enumerate() {
        match k.as_str() {
            "banding" => pokok = "banding",
            // Klaim milik pembeli: hasilnya berkebalikan bagi penjual.
            "klaim" if kata.get(i + 1).is_some_and(|k| k == "pembeli") => pokok = "klaim pembeli",
            "klaim" => pokok = "klaim",
            "disetujui" | "ditolak" => {
                let ragu = kata[..i]
                    .iter()
                    .any(|k| ["jika", "apabila", "bila", "kalau", "akan"].contains(&k.as_str()))
                    || kata[i.saturating_sub(3)..i]
                        .iter()
                        .any(|k| k == "tidak" || k == "belum");
                match (pokok, k.as_str()) {
                    ("klaim pembeli", "ditolak") => {}
                    _ if ragu => hasil.push(None),
                    ("banding", "disetujui") => hasil.push(Some(BandingDisetujui)),
                    ("banding", "ditolak") => hasil.push(Some(BandingDitolak)),
                    ("klaim", "disetujui") => hasil.push(Some(KlaimDisetujui)),
                    _ => hasil.push(None),
                }
            }
            _ => {}
        }
    }
    hasil
}

/// Satu-satunya nominal yang tertulis. "Rp1,5 juta" dan sejenisnya tidak ditebak.
fn nominal(lingkup: &[&str]) -> Option<Rupiah> {
    let mut hasil = None;
    for k in lingkup {
        let kecil = k.to_ascii_lowercase();
        for (i, _) in kecil.match_indices("rp") {
            if kecil[..i].ends_with(char::is_alphabetic) {
                continue;
            }
            let sisa = kecil[i + 2..].trim_start_matches(['.', ' ']);
            let panjang = sisa
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .unwrap_or(sisa.len());
            if panjang == 0 {
                continue;
            }
            let ekor = &sisa[panjang..];
            let satuan = ["juta", "jt", "ribu", "rb"]
                .iter()
                .any(|s| ekor.trim_start().starts_with(s));
            let desimal = ekor
                .strip_prefix(',')
                .is_some_and(|e| e.starts_with(|c: char| c.is_ascii_digit()));
            let n = Rupiah::baca(sisa[..panjang].trim_end_matches('.')).ok()?;
            if satuan || desimal || n.0 <= 0 || hasil.is_some_and(|h| h != n) {
                return None;
            }
            hasil = Some(n);
        }
    }
    hasil
}

/// Batas atas: "3-7 hari kerja" terbaca 7.
fn hari_kerja(lingkup: &[&str]) -> Option<u32> {
    lingkup
        .iter()
        .flat_map(|k| {
            kata(k)
                .windows(3)
                .filter(|w| w[1] == "hari" && w[2] == "kerja")
                .filter_map(|w| w[0].parse().ok())
                .collect::<Vec<u32>>()
        })
        .filter(|n| (1..=60).contains(n))
        .max()
}

fn entri(teks: &str, lingkup: &[&str], nomor: Option<&str>, tanggal: NaiveDate) -> Entri {
    use JenisKeputusan::{BukanKeputusan, TidakJelas};
    let semua: Vec<_> = lingkup
        .iter()
        .flat_map(|&k| putusan(k).into_iter().map(move |p| (p, k)))
        .collect();
    let (jenis, kutipan) = match semua.first() {
        Some(&(Some(j), k)) if semua.iter().all(|s| s.0 == Some(j)) => (j, k),
        Some(_) => (TidakJelas, teks.trim()),
        None => lingkup
            .iter()
            .find(|k| {
                let k = k.to_lowercase();
                k.contains("teruskan") || k.contains("ditinjau")
            })
            .map_or((TidakJelas, teks.trim()), |&k| (BukanKeputusan, k)),
    };
    let diputuskan = !matches!(jenis, TidakJelas | BukanKeputusan);
    let janji = hari_kerja(lingkup).filter(|_| diputuskan);
    Entri {
        nomor_pesanan: nomor.map(str::to_string),
        jenis,
        nominal: nominal(lingkup).filter(|_| diputuskan),
        janji_hari_kerja: janji,
        janji_sampai: janji.map(|n| tambah_hari_kerja(tanggal, n)),
        kutipan: kutipan.to_string(),
    }
}

/// Satu entri per nomor pesanan; tanpa nomor, satu entri kosong untuk ditanyakan ke penjual.
pub fn baca_aturan(teks: &str, tanggal: NaiveDate) -> Vec<Entri> {
    let kalimat = kalimat(teks);
    let nomor = nomor_pesanan(teks);
    if nomor.len() < 2 {
        return vec![entri(teks, &kalimat, nomor.first().copied(), tanggal)];
    }
    nomor
        .into_iter()
        .map(|n| {
            let lingkup: Vec<&str> = kalimat.iter().copied().filter(|k| k.contains(n)).collect();
            entri(teks, &lingkup, Some(n), tanggal)
        })
        .collect()
}
