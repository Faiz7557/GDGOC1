//! Menutup telepon dan email sebelum teks disimpan atau dikirim ke AI (TRD 12).

pub fn samar(teks: &str) -> String {
    telepon(&email(teks))
}

fn email(teks: &str) -> String {
    let lokal = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let domain = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
    let (mut hasil, mut sisa) = (String::new(), teks);
    while let Some(i) = sisa.find('@') {
        let depan = sisa[..i].trim_end_matches(lokal);
        let ekor = &sisa[i + 1..];
        let n = ekor.find(|c| !domain(c)).unwrap_or(ekor.len());
        let host = ekor[..n].trim_end_matches(['.', '-']);
        if depan.len() < i && host.contains('.') {
            hasil.push_str(depan);
            hasil.push_str("[email]");
            sisa = &ekor[host.len()..];
        } else {
            hasil.push_str(&sisa[..=i]);
            sisa = ekor;
        }
    }
    hasil + sisa
}

// ponytail: hanya nomor seluler (08, 628, +62); telepon rumah dan penulisan tak lazim lolos.
// Melebarkannya mudah memakan nomor resi.
fn telepon(teks: &str) -> String {
    let b = teks.as_bytes();
    let angka = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let (mut hasil, mut salin, mut i) = (String::new(), 0, 0);
    while i < b.len() {
        let awalan = ["+62", "08", "628"]
            .iter()
            .any(|a| b[i..].starts_with(a.as_bytes()));
        if !awalan || !boleh_mulai(&teks[..i]) {
            i += 1;
            continue;
        }
        let (mut ujung, mut jumlah) = (i + 1, usize::from(b[i] != b'+'));
        loop {
            while angka(ujung) {
                ujung += 1;
                jumlah += 1;
            }
            // Kelompok berikutnya: paling banyak dua pemisah lalu minimal tiga angka.
            let pemisah = b[ujung..]
                .iter()
                .take_while(|c| b" -.)".contains(c))
                .count();
            let lanjut = (ujung + pemisah..).take_while(|&j| angka(j)).count();
            if !(1..=2).contains(&pemisah) || lanjut < 3 || jumlah + lanjut > 15 {
                break;
            }
            ujung += pemisah;
        }
        let menempel = teks[ujung..].starts_with(char::is_alphanumeric);
        if (10..=15).contains(&jumlah) && !menempel {
            hasil.push_str(&teks[salin..i]);
            hasil.push_str("[telepon]");
            salin = ujung;
        }
        i = ujung;
    }
    hasil + &teks[salin..]
}

/// Bagian dari kode yang lebih panjang, rupiah, atau nomor berlabel tidak disentuh.
fn boleh_mulai(depan: &str) -> bool {
    let mut balik = depan.chars().rev();
    let menempel = match balik.next() {
        Some('.' | ',') => balik.next().is_some_and(|c| c.is_ascii_digit()),
        Some(c) => c.is_alphanumeric() || c == '-' || c == '+',
        None => false,
    };
    let label = depan.trim_end_matches([' ', ':', '#', '.']).to_lowercase();
    !menempel
        && !["rp", "pesanan", "resi", "order"]
            .iter()
            .any(|l| label.ends_with(l))
}
