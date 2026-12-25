//! Pembaca tanpa AI (AI Engineering bagian 4). Murni; yang tidak cocok menjadi `tidak_jelas`.

use crate::{aturan::JenisKeputusan, kalender::tambah_hari_kerja, uang::Rupiah};
use chrono::NaiveDate;
use std::collections::HashSet;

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
// pesan jadi `tidak_jelas`. Cocokkan hanya ke `dikenal` bila itu sering terjadi.
fn nomor_pesanan<'a>(teks: &'a str, dikenal: &HashSet<String>) -> Vec<&'a str> {
    let mut hasil: Vec<&str> = Vec::new();
    for t in teks.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        let t = t.trim_matches('-');
        let mirip = (4..=40).contains(&t.len())
            && t.bytes().any(|b| b.is_ascii_alphabetic())
            && t.bytes().filter(u8::is_ascii_digit).count() >= 3
            && !t.to_ascii_lowercase().starts_with("rp");
        if (mirip || dikenal.contains(t)) && !hasil.contains(&t) {
            hasil.push(t);
        }
    }
    hasil
}

/// Keputusan yang disebut satu kalimat. `None`: ada kata putusan yang artinya tidak pasti.
fn putusan(kalimat: &str, banyak_nomor: bool) -> Vec<Option<JenisKeputusan>> {
    use JenisKeputusan::*;
    let kata = kata(kalimat);
    let ada = |cari: &[&str]| kata.iter().any(|k| cari.contains(&k.as_str()));
    // Syarat di mana pun dalam kalimat membuat putusannya belum tentu.
    let bersyarat = kalimat.ends_with('?')
        || ada(&[
            "jika", "apabila", "bila", "kalau", "akan", "dapat", "bilamana", "syarat",
        ]);
    let mut hasil = Vec::new();
    let mut pokok = "";
    for (i, k) in kata.iter().enumerate() {
        match k.as_str() {
            "keberatan" => pokok = "keberatan",
            // "keberatan atas banding" diputus sebagai keberatan, bukan banding.
            "banding" | "klaim" if pokok == "keberatan" => {}
            "banding" => pokok = "banding",
            // Klaim milik pembeli: hasilnya berkebalikan bagi penjual.
            "klaim" if kata.get(i + 1).is_some_and(|k| k == "pembeli") => pokok = "klaim pembeli",
            "klaim" => pokok = "klaim",
            "disetujui" | "ditolak" => {
                let ingkar = kata[i.saturating_sub(3)..i]
                    .iter()
                    .any(|k| k == "tidak" || k == "belum");
                match (pokok, k.as_str()) {
                    ("klaim pembeli", "ditolak") => {}
                    _ if bersyarat || ingkar || banyak_nomor || ada(&["pembeli"]) => {
                        hasil.push(None)
                    }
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

/// Kata yang bisa membalik putusan yang disebut di kalimat lain.
fn membatalkan(kalimat: &str) -> bool {
    kata(kalimat).iter().any(|k| {
        ["batal", "cabut", "menolak", "gagal"]
            .iter()
            .any(|akar| k.contains(akar))
    })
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

fn entri(
    teks: &str,
    lingkup: &[&str],
    nomor: Option<&str>,
    tanggal: NaiveDate,
    dikenal: &HashSet<String>,
) -> Entri {
    use JenisKeputusan::{BukanKeputusan, TidakJelas};
    let semua: Vec<_> = lingkup
        .iter()
        .flat_map(|&k| {
            let banyak = nomor_pesanan(k, dikenal).len() > 1;
            putusan(k, banyak).into_iter().map(move |p| (p, k))
        })
        .collect();
    let (jenis, kutipan) = match semua.first() {
        _ if lingkup.iter().any(|k| membatalkan(k)) => (TidakJelas, teks.trim()),
        Some(&(Some(j), k)) if semua.iter().all(|s| s.0 == Some(j)) => (j, k),
        Some(_) => (TidakJelas, teks.trim()),
        // Bisa sudah diputus walau berbunyi "ditinjau"; jangan sampai tidak ditanyakan.
        None if lingkup.iter().flat_map(|k| kata(k)).any(|k| {
            ["memutuskan", "mendukung", "pembeli", "setelah", "berpihak"].contains(&k.as_str())
        }) =>
        {
            (TidakJelas, teks.trim())
        }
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
        nominal: nominal(&[kutipan]).filter(|_| diputuskan),
        janji_hari_kerja: janji,
        janji_sampai: janji.map(|n| tambah_hari_kerja(tanggal, n)),
        kutipan: kutipan.to_string(),
    }
}

/// Satu entri per nomor pesanan; tanpa nomor, satu entri kosong untuk ditanyakan ke penjual.
/// `dikenal`: nomor pesanan ruang ini, supaya yang angka semua juga terbaca.
pub fn baca_aturan(teks: &str, tanggal: NaiveDate, dikenal: &HashSet<String>) -> Vec<Entri> {
    let kalimat = kalimat(teks);
    let nomor = nomor_pesanan(teks, dikenal);
    if nomor.len() < 2 {
        return vec![entri(
            teks,
            &kalimat,
            nomor.first().copied(),
            tanggal,
            dikenal,
        )];
    }
    nomor
        .into_iter()
        .map(|n| {
            // Kalimat tanpa nomor yang membatalkan berlaku untuk semuanya.
            let lingkup: Vec<&str> = kalimat
                .iter()
                .copied()
                .filter(|k| {
                    let di_kalimat = nomor_pesanan(k, dikenal);
                    di_kalimat.contains(&n) || (di_kalimat.is_empty() && membatalkan(k))
                })
                .collect();
            entri(teks, &lingkup, Some(n), tanggal, dikenal)
        })
        .collect()
}
