use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Utc, Weekday};

// SKB 3 Menteri 2026 dan 2027 (TRD 6.6). Tahun lain hanya melewati Sabtu dan Minggu.
const LIBUR: &[&str] = &[
    "2026-01-01",
    "2026-01-16",
    "2026-02-16",
    "2026-02-17",
    "2026-03-18",
    "2026-03-19",
    "2026-03-20",
    "2026-03-21",
    "2026-03-22",
    "2026-03-23",
    "2026-03-24",
    "2026-04-03",
    "2026-04-05",
    "2026-05-01",
    "2026-05-14",
    "2026-05-15",
    "2026-05-27",
    "2026-05-28",
    "2026-05-31",
    "2026-06-01",
    "2026-06-16",
    "2026-08-17",
    "2026-08-25",
    "2026-12-24",
    "2026-12-25",
    "2027-01-01",
    "2027-01-05",
    "2027-02-05",
    "2027-02-06",
    "2027-03-08",
    "2027-03-09",
    "2027-03-10",
    "2027-03-11",
    "2027-03-12",
    "2027-03-15",
    "2027-03-25",
    "2027-03-26",
    "2027-03-28",
    "2027-05-01",
    "2027-05-06",
    "2027-05-17",
    "2027-05-18",
    "2027-05-19",
    "2027-05-20",
    "2027-06-01",
    "2027-06-06",
    "2027-08-15",
    "2027-08-17",
    "2027-12-24",
    "2027-12-25",
    "2027-12-26",
];

/// Hari mulai tidak dihitung.
pub fn tambah_hari_kerja(mulai: NaiveDate, n: u32) -> NaiveDate {
    let mut hari = mulai;
    let mut sisa = n;
    while sisa > 0 {
        hari = hari.succ_opt().expect("tanggal di luar jangkauan");
        let akhir_pekan = matches!(hari.weekday(), Weekday::Sat | Weekday::Sun);
        if !akhir_pekan && !LIBUR.contains(&hari.to_string().as_str()) {
            sisa -= 1;
        }
    }
    hari
}

pub fn hari_ini_wib(sekarang: DateTime<Utc>) -> NaiveDate {
    (sekarang + TimeDelta::hours(7)).date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(teks: &str) -> NaiveDate {
        teks.parse().unwrap()
    }

    #[test]
    fn hari_kerja() {
        for (mulai, n, hasil) in [
            ("2026-12-28", 14, "2027-01-19"),
            ("2026-12-08", 7, "2026-12-17"),
            ("2026-12-22", 7, "2027-01-06"),
            ("2027-03-05", 5, "2027-03-22"),
        ] {
            assert_eq!(tambah_hari_kerja(t(mulai), n), t(hasil));
        }
    }

    #[test]
    fn daftar_libur() {
        assert_eq!(LIBUR.len(), 51);
        // Perbandingan teks: salah ketik akan diam-diam tidak pernah cocok.
        for libur in LIBUR {
            assert_eq!(t(libur).to_string(), *libur);
        }
        assert!(LIBUR.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn tengah_malam_wib() {
        for (utc, wib) in [
            ("2026-12-27T16:59:59Z", "2026-12-27"),
            ("2026-12-27T17:00:00Z", "2026-12-28"),
            ("2026-12-27T17:30:00Z", "2026-12-28"),
        ] {
            assert_eq!(hari_ini_wib(utc.parse().unwrap()), t(wib), "{utc}");
        }
    }
}
