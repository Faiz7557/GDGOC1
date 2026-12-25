//! Menulis tiga berkas toko contoh (TRD bagian 9) ke `contoh/`. Semua data rekaan.

use rust_xlsxwriter::{DocProperties, ExcelDateTime, Workbook, XlsxError};

#[derive(Clone)]
enum S {
    T(&'static str),
    A(i64),
    K,
}
use S::{A, K, T};

const PEMBELI: [&str; 3] = ["Username (Pembeli)", "Nama Penerima", "No. Telepon"];
const RUPIAH: [&str; 10] = [
    "Harga Produk",
    "Jumlah Pengembalian Dana ke Pembeli",
    "Kompensasi",
    "Ongkir Dibayar Pembeli",
    "Ongkos Kirim yang Dibayarkan ke Jasa Kirim",
    "Ongkos Kirim Pengembalian Barang",
    "Biaya Administrasi",
    "Biaya Proses Pesanan",
    "PPh 22",
    "Total Penghasilan",
];

struct Pesanan {
    nomor: &'static str,
    dibuat: &'static str,
    dilepas: &'static str,
    /// Urutannya sama dengan `RUPIAH` tanpa total.
    nilai: [i64; 9],
}

fn p(nomor: &'static str, dibuat: &'static str, dilepas: &'static str, nilai: [i64; 9]) -> Pesanan {
    Pesanan {
        nomor,
        dibuat,
        dilepas,
        nilai,
    }
}

fn pembeli() -> [S; 3] {
    [
        T("pembeli_rekaan"),
        T("Penerima rekaan"),
        T("0800-0000-0000"),
    ]
}

fn penghasilan(pesanan: &[Pesanan]) -> Vec<Vec<S>> {
    let mut judul = vec![
        T("No. Pesanan"),
        T("Waktu Pesanan Dibuat"),
        T("Tanggal Dana Dilepaskan"),
    ];
    judul.extend(RUPIAH.iter().chain(&PEMBELI).map(|n| T(n)));
    let mut hasil = vec![judul];
    for p in pesanan {
        let mut baris = vec![T(p.nomor), T(p.dibuat), T(p.dilepas)];
        // Kompensasi hanya keterangan, tidak ikut total.
        let total = p.nilai.iter().sum::<i64>() - p.nilai[2];
        baris.extend(p.nilai.iter().chain([&total]).map(|&n| A(n)));
        baris.extend(pembeli());
        hasil.push(baris);
    }
    hasil
}

fn periode(dari: &'static str, sampai: &'static str) -> Vec<Vec<S>> {
    vec![vec![T("Dari"), T(dari)], vec![T("ke"), T(sampai)]]
}

fn penyesuaian(baris: Vec<Vec<S>>) -> Vec<Vec<S>> {
    let judul = [
        "No.",
        "Tanggal Penyesuaian",
        "Tipe Penyesuaian",
        "Alasan",
        "Biaya Penyesuaian",
        "No. Pesanan",
    ];
    [vec![judul.map(T).into()], baris].concat()
}

fn tulis(nama: &str, lembar: &[(&str, Vec<Vec<S>>)]) -> Result<(), XlsxError> {
    let mut buku = Workbook::new();
    // Tanpa tanggal tetap, tiap pembuatan menghasilkan sidik berkas yang berbeda.
    let tanggal = ExcelDateTime::from_ymd(2026, 12, 28)?;
    buku.set_properties(&DocProperties::new().set_creation_datetime(&tanggal));
    for (nama, baris) in lembar {
        let l = buku.add_worksheet();
        l.set_name(*nama)?;
        for (r, isi) in baris.iter().enumerate() {
            for (c, sel) in isi.iter().enumerate() {
                let (r, c) = (r as u32, c as u16);
                match sel {
                    T(t) => l.write_string(r, c, *t)?,
                    A(a) => l.write_number(r, c, *a as f64)?,
                    K => continue,
                };
            }
        }
    }
    buku.save(format!("{}/contoh/{nama}", env!("CARGO_MANIFEST_DIR")))
}

fn main() -> Result<(), XlsxError> {
    std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/contoh"))?;

    // Kolom: harga, dana kembali, kompensasi, ongkir pembeli, ongkir jasa kirim,
    // ongkir retur, admin, proses, PPh 22.
    let agustus = [
        p(
            "SIM-1012",
            "2026-07-27",
            "2026-08-03",
            [2_500_000, 0, 0, 0, 0, 0, -100_000, -1_250, -12_500],
        ),
        p(
            "SIM-1013",
            "2026-07-28",
            "2026-08-04",
            [3_000_000, 0, 0, 0, 0, 0, -120_000, -1_250, -15_000],
        ),
        p(
            "SIM-1014",
            "2026-07-29",
            "2026-08-05",
            [2_000_000, 0, 0, 0, 0, 0, -80_000, -1_250, -10_000],
        ),
    ];
    tulis(
        "penghasilan-agustus-september.xlsx",
        &[
            ("Summary", periode("2026-08-01", "2026-09-30")),
            ("Income", penghasilan(&agustus)),
            (
                "Adjustment",
                penyesuaian(vec![vec![
                    A(1),
                    T("2026-08-20"),
                    T("Pengembalian PPh 22"),
                    T("Pengembalian pungutan PPh 22"),
                    A(22_500),
                    K,
                ]]),
            ),
        ],
    )?;

    let desember = [
        p(
            "SIM-1001",
            "2026-11-28",
            "2026-12-16",
            [0, 0, 0, 0, 0, -1_953_000, 0, 0, 0],
        ),
        p(
            "SIM-1002",
            "2026-11-27",
            "2026-12-21",
            [214_400, 0, 214_400, 0, 0, 0, 0, 0, 0],
        ),
        p(
            "SIM-1003",
            "2026-12-03",
            "2026-12-09",
            [0, 0, 0, 0, 0, 0, -41_250, 0, 0],
        ),
        p(
            "SIM-1004",
            "2026-12-04",
            "2026-12-10",
            [0, 0, 0, 0, 0, 0, -18_900, 0, 0],
        ),
        p(
            "SIM-1005",
            "2026-11-29",
            "2026-12-15",
            [0, 0, 0, 0, 0, -24_000, 0, 0, 0],
        ),
        p(
            "SIM-1006",
            "2026-11-30",
            "2026-12-19",
            [0, 0, 0, 0, 0, -33_892, 0, 0, 0],
        ),
        p(
            "SIM-1007",
            "2026-12-02",
            "2026-12-11",
            [150_000, 0, 0, 12_000, -36_000, 0, -6_000, -1_250, 0],
        ),
        p(
            "SIM-1008",
            "2026-12-01",
            "2026-12-18",
            [0, 0, 0, 0, 0, -28_500, 0, 0, 0],
        ),
        p(
            "SIM-1009",
            "2026-11-12",
            "2026-12-02",
            [320_000, 0, 0, 15_000, -60_000, 0, -12_800, -1_250, 0],
        ),
        p(
            "SIM-1010",
            "2026-12-05",
            "2026-12-20",
            [0, 0, 0, 0, 0, -19_000, 0, 0, 0],
        ),
        p(
            "SIM-1011",
            "2026-12-06",
            "2026-12-14",
            [200_000, -50_000, 0, 0, 0, 0, -12_000, 0, 0],
        ),
    ];
    let selisih = vec![
        vec![
            T("No. Pesanan"),
            T("Estimasi Ongkos Kirim"),
            T("Ongkos Kirim yang Dibayarkan"),
            T("Discrepancy reason"),
        ],
        vec![
            T("SIM-1007"),
            A(12_000),
            A(36_000),
            T("Berat paket berbeda"),
        ],
        vec![
            T("SIM-1009"),
            A(15_000),
            A(60_000),
            T("Berat paket berbeda"),
        ],
    ];
    tulis(
        "penghasilan-desember.xlsx",
        &[
            ("Summary", periode("2026-12-01", "2026-12-27")),
            ("Income", penghasilan(&desember)),
            (
                "Adjustment",
                penyesuaian(vec![vec![
                    A(1),
                    T("2026-12-18"),
                    T("Pengembalian biaya administrasi"),
                    T("Pesanan dibatalkan"),
                    A(18_900),
                    T("SIM-1004"),
                ]]),
            ),
            ("Shipping Fee Discrepancy", selisih),
        ],
    )?;

    // SIM-1015 (klaim disetujui, dana belum masuk) hanya ada di ekspor ini.
    let mut judul = vec![
        T("No. Pesanan"),
        T("Status Pesanan"),
        T("Waktu Pesanan Dibuat"),
    ];
    judul.extend(PEMBELI.iter().map(|n| T(n)));
    let mut ekspor = vec![judul];
    for p in agustus.iter().chain(&desember) {
        let batal = ["SIM-1003", "SIM-1004"].contains(&p.nomor);
        let status = if batal { "Batal" } else { "Selesai" };
        let mut baris = vec![T(p.nomor), T(status), T(p.dibuat)];
        baris.extend(pembeli());
        ekspor.push(baris);
    }
    let mut baris = vec![T("SIM-1015"), T("Selesai"), T("2026-12-07")];
    baris.extend(pembeli());
    ekspor.push(baris);
    tulis("pesanan.xlsx", &[("orders", ekspor)])
}
