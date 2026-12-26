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

/// Nomor seluler (08, 62 8, +62) atau telepon rumah yang kode areanya terpisah.
fn awal_telepon(b: &[u8]) -> bool {
    let seluler = b.starts_with(b"+62")
        || b.starts_with(b"08")
        || b.starts_with(b"628")
        || b.strip_prefix(b"62").is_some_and(|s| {
            let p = pemisah(s);
            p > 0 && s[p..].starts_with(b"8")
        });
    let area = b.iter().take_while(|c| c.is_ascii_digit()).count();
    let rumah = b.first() == Some(&b'0')
        && matches!(b.get(1), Some(b'2'..=b'7'))
        && (3..=4).contains(&area)
        && pemisah(&b[area..]) > 0;
    seluler || rumah
}

/// Panjang byte pemisah di awal `b`, paling banyak tiga tanda (" / ").
fn pemisah(b: &[u8]) -> usize {
    let mut n = 0;
    for _ in 0..3 {
        n += match b.get(n) {
            Some(c) if b" -.()/".contains(c) => 1,
            _ if b[n..].starts_with("\u{2013}".as_bytes()) => 3,
            _ => break,
        };
    }
    n
}

// ponytail: penulisan tak lazim (angka satu-satu, huruf O) lolos; melebarkannya mudah memakan
// nomor resi.
fn telepon(teks: &str) -> String {
    let b = teks.as_bytes();
    let angka = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let (mut hasil, mut salin, mut i) = (String::new(), 0, 0);
    while i < b.len() {
        if !awal_telepon(&b[i..]) || !boleh_mulai(&teks[..i]) {
            i += 1;
            continue;
        }
        let (mut ujung, mut jumlah) = (i + 1, usize::from(b[i] != b'+'));
        // Kelompok dua angka hanya lazim sesudah "+62" atau "0812"; tanpa itu tanggal termakan.
        let pendek = b[i] == b'+' || (i..i + 4).all(angka);
        // "628.500.000" tanpa "+" lebih mungkin uang.
        let deret = teks[i..]
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .next()
            .unwrap_or("")
            .trim_end_matches('.');
        if b[i] == b'6' && deret.contains('.') && deret.split('.').skip(1).all(|k| k.len() == 3) {
            i += deret.len();
            continue;
        }
        loop {
            while angka(ujung) {
                ujung += 1;
                jumlah += 1;
            }
            let p = pemisah(&b[ujung..]);
            let lanjut = (ujung + p..).take_while(|&j| angka(j)).count();
            // Kelompok dua angka hanya selagi nomornya belum utuh, supaya "12 Des" tidak ikut.
            let cukup = lanjut >= 3 || lanjut == 2 && pendek && jumlah < 12;
            if p == 0 || !cukup || jumlah + lanjut > 15 {
                break;
            }
            ujung += p;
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
    // Hanya ujungnya yang dilihat, supaya teks panjang tetap diproses linear.
    let ujung: String = depan
        .trim_end_matches([' ', ':', '#', '.'])
        .chars()
        .rev()
        .take(20)
        .collect();
    let label: String = ujung.chars().rev().collect::<String>().to_lowercase();
    let mut balik = depan.chars().rev();
    let menempel = match balik.next() {
        Some('.' | ',') => balik.next().is_some_and(|c| c.is_ascii_digit()),
        Some(c) => c.is_alphanumeric() || c == '-' || c == '+',
        None => false,
    };
    // "WA0812..." ditulis menempel.
    let sapaan = ["wa", "whatsapp", "hp", "telp"].iter().any(|s| {
        depan
            .len()
            .checked_sub(s.len())
            .and_then(|n| depan.get(n..).map(|ekor| (n, ekor)))
            .is_some_and(|(n, ekor)| {
                ekor.eq_ignore_ascii_case(s) && !depan[..n].ends_with(char::is_alphanumeric)
            })
    });
    (!menempel || sapaan)
        && !["rp", "pesanan", "resi", "order"]
            .iter()
            .any(|l| label.ends_with(l))
}
