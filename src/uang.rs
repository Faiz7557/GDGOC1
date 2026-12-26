use std::fmt;
use std::iter::Sum;
use std::ops::{Add, Neg, Sub};

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rupiah(pub i64);

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct UangSalah;

// R11: satu nominal dari luar dibatasi, supaya penjumlahan tidak pernah meluap.
const BATAS_NOMINAL: i64 = 1_000_000_000_000;

impl Rupiah {
    pub fn baca(teks: &str) -> Result<Rupiah, UangSalah> {
        let mut s = teks.trim();
        if s.is_empty() || s == "-" {
            return Ok(Rupiah(0));
        }
        let mut negatif = false;
        if let Some(dalam) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
            negatif = true;
            s = dalam.trim();
        }
        // Tanda boleh di depan atau sesudah "Rp", tetapi hanya sekali.
        let mut minus = |s: &mut &str| {
            if !negatif && let Some(sisa) = s.strip_prefix('-') {
                negatif = true;
                *s = sisa.trim_start();
            }
        };
        minus(&mut s);
        if s.get(..2).is_some_and(|x| x.eq_ignore_ascii_case("rp")) {
            s = s[2..].trim_start();
        }
        minus(&mut s);

        // Titik hanya pemisah ribuan; "12.34" tidak boleh terbaca 1234.
        let mut kelompok = s.split('.');
        let kepala = kelompok.next().unwrap_or_default();
        // "0.123" adalah desimal, bukan seratus dua puluh tiga.
        if s.contains('.') && (!(1..=3).contains(&kepala.len()) || kepala.starts_with('0')) {
            return Err(UangSalah);
        }
        if kepala.is_empty() || kelompok.any(|k| k.len() != 3) {
            return Err(UangSalah);
        }
        let mut n: i64 = 0;
        for c in s.chars().filter(|&c| c != '.') {
            let angka = c.to_digit(10).ok_or(UangSalah)?;
            n = n
                .checked_mul(10)
                .and_then(|n| n.checked_add(angka.into()))
                .ok_or(UangSalah)?;
        }
        if n > BATAS_NOMINAL {
            return Err(UangSalah);
        }
        Ok(Rupiah(if negatif { -n } else { n }))
    }

    /// Hanya untuk sel angka Excel.
    pub fn dari_sel(sel: f64) -> Result<Rupiah, UangSalah> {
        // NaN dan tak hingga punya fract() NaN, jadi ikut tertolak.
        if sel.fract() == 0.0 && sel.abs() <= BATAS_NOMINAL as f64 {
            Ok(Rupiah(sel as i64))
        } else {
            Err(UangSalah)
        }
    }
}

impl From<i64> for Rupiah {
    fn from(n: i64) -> Self {
        Rupiah(n)
    }
}

// Build rilis membungkus luapan tanpa suara; untuk uang lebih baik berhenti.
const MELUAP: &str = "Rupiah meluap";

impl Add for Rupiah {
    type Output = Rupiah;
    fn add(self, lain: Rupiah) -> Rupiah {
        Rupiah(self.0.checked_add(lain.0).expect(MELUAP))
    }
}

impl Sub for Rupiah {
    type Output = Rupiah;
    fn sub(self, lain: Rupiah) -> Rupiah {
        Rupiah(self.0.checked_sub(lain.0).expect(MELUAP))
    }
}

impl Neg for Rupiah {
    type Output = Rupiah;
    fn neg(self) -> Rupiah {
        Rupiah(self.0.checked_neg().expect(MELUAP))
    }
}

impl Sum for Rupiah {
    fn sum<I: Iterator<Item = Rupiah>>(deret: I) -> Rupiah {
        deret.fold(Rupiah(0), Add::add)
    }
}

impl fmt::Display for Rupiah {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let angka = self.0.unsigned_abs().to_string();
        f.write_str(if self.0 < 0 { "-Rp" } else { "Rp" })?;
        for (i, c) in angka.chars().enumerate() {
            if i > 0 && (angka.len() - i) % 3 == 0 {
                f.write_str(".")?;
            }
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baca_uang() {
        for (teks, n) in [
            ("90.000", 90000),
            ("-1953000", -1953000),
            ("Rp 33.300", 33300),
            ("RP -22.000\n", -22000),
            ("(5.000)", -5000),
            ("-", 0),
            ("", 0),
            ("Rp4.264.650", 4264650),
        ] {
            assert_eq!(Rupiah::baca(teks), Ok(Rupiah(n)), "{teks}");
        }
        for teks in ["1.234,50", "12.34", "abc", "1.0000", "0.123", "01.234"] {
            assert!(Rupiah::baca(teks).is_err(), "{teks}");
        }
        assert!(Rupiah::dari_sel(1234.5).is_err());
        assert_eq!(Rupiah(-1953000).to_string(), "-Rp1.953.000");
    }

    #[test]
    fn masukan_aneh_ditolak() {
        let tiga_puluh = "9".repeat(30);
        for teks in [
            tiga_puluh.as_str(),
            "9.223.372.036.854.775.808",
            "Rp",
            "()",
            "(-5.000)",
            "--5",
            "+5",
            "1234.567",
            ".000",
            "1..000",
            "5.000)",
            "Rp½",
            "é",
            "١٢",
        ] {
            assert_eq!(Rupiah::baca(teks), Err(UangSalah), "{teks}");
        }
    }

    #[test]
    fn batas_satu_nominal() {
        for n in [1_000_000_000_000, -1_000_000_000_000] {
            assert_eq!(Rupiah::baca(&n.to_string()), Ok(Rupiah(n)));
            assert_eq!(Rupiah::dari_sel(n as f64), Ok(Rupiah(n)));
            let lewat = n + n.signum();
            assert_eq!(Rupiah::baca(&lewat.to_string()), Err(UangSalah));
            assert_eq!(Rupiah::dari_sel(lewat as f64), Err(UangSalah));
        }
    }

    #[test]
    fn sel_excel() {
        assert_eq!(Rupiah::dari_sel(-22000.0), Ok(Rupiah(-22000)));
        for sel in [
            0.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            9_007_199_254_740_992.0,
            -9_007_199_254_740_992.0,
            1e30,
        ] {
            assert_eq!(Rupiah::dari_sel(sel), Err(UangSalah), "{sel}");
        }
    }

    #[test]
    fn hitung_dan_tampil() {
        assert_eq!(Rupiah(5) + Rupiah(7), Rupiah(12));
        assert_eq!(Rupiah(5) - Rupiah(7), Rupiah(-2));
        assert_eq!(-Rupiah(5), Rupiah(-5));
        assert_eq!([1, 2, 3].map(Rupiah).into_iter().sum::<Rupiah>(), Rupiah(6));
        assert_eq!(Rupiah(0).to_string(), "Rp0");
        assert_eq!(Rupiah(999).to_string(), "Rp999");
        assert_eq!(Rupiah(1000).to_string(), "Rp1.000");
        assert_eq!(Rupiah(i64::MIN).to_string(), "-Rp9.223.372.036.854.775.808");
    }

    #[test]
    #[should_panic(expected = "Rupiah meluap")]
    fn meluap_tidak_diam() {
        let _ = Rupiah(i64::MAX) + Rupiah(1);
    }
}
