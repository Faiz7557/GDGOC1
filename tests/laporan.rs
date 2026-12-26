#[path = "bersama/xlsx.rs"]
mod xlsx;

use chrono::NaiveDate;
use penagih_hak::galat::Galat;
use penagih_hak::laporan::{BarisPenghasilan, GalatLaporan, Laporan, Penghasilan, urai};
use penagih_hak::uang::Rupiah;
use xlsx::*;

const JUDUL: [&str; 7] = [
    "No. Pesanan",
    "No. Pengajuan",
    "Waktu Pesanan Dibuat",
    "Tanggal Dana Dilepaskan",
    "Total Penghasilan",
    "Harga Produk",
    "Biaya Administrasi",
];

fn judul() -> Vec<S> {
    JUDUL.map(T).to_vec()
}

fn pesanan(nomor: S, total: f64, harga: f64, admin: f64) -> Vec<S> {
    vec![
        nomor,
        T("PJ-1"),
        T("2026-12-02 08:39"),
        T("2026-12-10"),
        A(total),
        A(harga),
        A(admin),
    ]
}

fn penghasilan(isi: &[u8]) -> Penghasilan {
    match urai(isi).unwrap() {
        Laporan::Penghasilan(p) => p,
        lain => panic!("bukan penghasilan: {lain:?}"),
    }
}

fn satu_sheet(baris: Vec<Vec<S>>) -> Penghasilan {
    penghasilan(&buku(&[("Income", baris)]))
}

fn nilai(b: &BarisPenghasilan, nama: &str) -> Option<i64> {
    b.komponen.iter().find(|k| k.0 == nama).map(|k| k.1.0)
}

fn kode(p: &Penghasilan) -> Vec<&str> {
    p.peringatan.iter().map(|w| w.kode).collect()
}

fn tgl(t: &str) -> Option<NaiveDate> {
    Some(t.parse().unwrap())
}

#[test]
fn format_baru_dan_lama_terbaca() {
    let baru = penghasilan(&buku(&[
        (
            "Summary",
            vec![
                vec![T("Laporan Penghasilan")],
                vec![T("Dari"), T("2026-12-01")],
                vec![T("ke"), T("2026-12-31")],
            ],
        ),
        (
            "Penghasilan - 1",
            vec![judul(), pesanan(T("SIM-0001"), 90000.0, 100000.0, -10000.0)],
        ),
        (
            "Penghasilan - 2",
            vec![judul(), pesanan(T("SIM-0002"), 45000.0, 50000.0, -5000.0)],
        ),
    ]));
    assert_eq!(
        (baru.dari, baru.sampai),
        (tgl("2026-12-01"), tgl("2026-12-31"))
    );
    let nomor: Vec<_> = baru.pesanan.iter().map(|p| p.nomor.as_str()).collect();
    assert_eq!(nomor, ["SIM-0001", "SIM-0002"]);
    let b = &baru.pesanan[1];
    assert_eq!(
        (b.no_pengajuan.as_str(), b.sheet.as_str(), b.baris),
        ("PJ-1", "Penghasilan - 2", 2)
    );
    assert_eq!(
        (b.dibuat, b.dilepas),
        (tgl("2026-12-02"), tgl("2026-12-10"))
    );
    assert_eq!(nilai(b, "Total Penghasilan"), Some(45000));
    assert_eq!(nilai(b, "Biaya Administrasi"), Some(-5000));
    assert!(b.total_cocok);
    assert!(baru.peringatan.is_empty(), "{:?}", baru.peringatan);

    let lama = satu_sheet(vec![
        judul(),
        vec![
            T("SIM-0003"),
            K,
            A(46358.5),
            K,
            T("Rp 33.300"),
            T("33.300"),
            T("-"),
        ],
    ]);
    assert_eq!(lama.pesanan[0].dibuat, tgl("2026-12-02"));
    assert_eq!(lama.pesanan[0].dilepas, None);
    assert_eq!(
        lama.pesanan[0].komponen,
        [
            ("Total Penghasilan".to_string(), Rupiah(33300)),
            ("Harga Produk".to_string(), Rupiah(33300))
        ]
    );
}

#[test]
fn judul_di_baris_ke_6() {
    let mut baris = vec![vec![T("Keterangan")]; 5];
    let mut j = judul();
    j[0] = T("  no.\n  PESANAN ");
    baris.push(j);
    baris.push(pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0));
    let p = satu_sheet(baris);
    assert_eq!(p.pesanan[0].baris, 7);

    let mut terlalu_bawah = vec![vec![T("Keterangan")]; 20];
    terlalu_bawah.push(judul());
    let galat = urai(&buku(&[("Income", terlalu_bawah)])).unwrap_err();
    assert_eq!(galat, GalatLaporan::KolomHilang("No. Pesanan"));
}

#[test]
fn penyesuaian_dan_selisih_terbaca() {
    let p = penghasilan(&buku(&[
        (
            "Income",
            vec![judul(), pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0)],
        ),
        (
            "Adjustment",
            vec![
                vec![T("Rincian Penyesuaian")],
                vec![
                    T("No."),
                    T("Tanggal Penyesuaian"),
                    T("Tipe Penyesuaian"),
                    T("Alasan"),
                    T("Biaya Penyesuaian"),
                    T("No. Pesanan"),
                ],
                vec![
                    A(1.0),
                    T("2026-12-11"),
                    T("Ongkir retur"),
                    T("Banding"),
                    A(-19000.0),
                    T("SIM-0001"),
                ],
                vec![A(2.0), T("2026-12-12"), T("PPh 22"), K, T("5.000"), T("-")],
                vec![K, K, K, T("Total Biaya"), A(-14000.0)],
            ],
        ),
        (
            "Shipping Fee Discrepancy",
            vec![
                vec![
                    T("No. Pesanan"),
                    T("Estimasi Ongkos Kirim (Rp)"),
                    T("Ongkos Kirim yang Dibayarkan ke Jasa Kirim"),
                    T("Discrepancy reason"),
                ],
                vec![T("SIM-0001"), A(12000.0), A(36000.0), T("Berat berbeda")],
            ],
        ),
    ]));
    assert_eq!(p.penyesuaian.len(), 2, "{:?}", p.peringatan);
    let a = &p.penyesuaian[0];
    assert_eq!(a.tanggal, tgl("2026-12-11"));
    assert_eq!(
        (a.tipe.as_str(), a.alasan.as_str()),
        ("Ongkir retur", "Banding")
    );
    assert_eq!((a.jumlah, a.baris), (Rupiah(-19000), 3));
    assert_eq!(a.nomor_pesanan.as_deref(), Some("SIM-0001"));
    assert_eq!(p.penyesuaian[1].nomor_pesanan, None);
    assert_eq!(p.penyesuaian[1].jumlah, Rupiah(5000));

    let s = &p.selisih[0];
    assert_eq!(
        (s.nomor.as_str(), s.estimasi, s.aktual, s.baris),
        ("SIM-0001", Rupiah(12000), Rupiah(36000), 2)
    );
    assert_eq!(s.alasan, "Berat berbeda");
    assert!(p.peringatan.is_empty(), "{:?}", p.peringatan);
}

#[test]
fn nomor_pesanan_angka_tetap_utuh() {
    let p = satu_sheet(vec![
        judul(),
        pesanan(A(2612280001234567.0), 9000.0, 10000.0, -1000.0),
    ]);
    assert_eq!(p.pesanan[0].nomor, "2612280001234567");
}

#[test]
fn nomor_pesanan_terlalu_panjang_ditolak() {
    let p = satu_sheet(vec![
        judul(),
        pesanan(A(26122800012345678.0), 9000.0, 10000.0, -1000.0),
        pesanan(T("SIM 0002"), 9000.0, 10000.0, -1000.0),
        pesanan(T("SIM-0003"), 9000.0, 10000.0, -1000.0),
    ]);
    assert_eq!(p.pesanan.len(), 1);
    assert_eq!(p.pesanan[0].nomor, "SIM-0003");
    assert_eq!(kode(&p), ["nomor_tidak_utuh", "nomor_tidak_sah"]);
    assert_eq!(p.peringatan[0].baris, Some(2));
}

#[test]
fn kolom_baru_menjadi_peringatan() {
    let mut j = judul();
    j.push(T("Biaya Ajaib"));
    let mut b = pesanan(T("SIM-0001"), 8000.0, 10000.0, -1000.0);
    b.push(A(-1000.0));
    let p = satu_sheet(vec![j, b]);
    assert_eq!(kode(&p), ["kolom_tidak_dikenal"]);
    assert!(p.peringatan[0].pesan.contains("Biaya Ajaib"));
    assert!(!p.pesanan[0].total_cocok);
}

#[test]
fn total_tidak_cocok_ditandai() {
    let p = satu_sheet(vec![
        judul(),
        pesanan(T("SIM-0001"), 9002.0, 10000.0, -1000.0),
        pesanan(T("SIM-0002"), 9001.0, 10000.0, -1000.0),
        pesanan(T("SIM-0003"), 8998.0, 10000.0, -1000.0),
    ]);
    let cocok: Vec<_> = p.pesanan.iter().map(|b| b.total_cocok).collect();
    assert_eq!(cocok, [false, true, false]);
}

#[test]
fn sel_rupiah_tidak_terbaca_ditandai() {
    let mut b = pesanan(T("SIM-0001"), 9000.0, 9000.0, 0.0);
    b[6] = T("1.234,50");
    let p = satu_sheet(vec![judul(), b]);
    assert_eq!(kode(&p), ["angka_salah"]);
    assert!(p.peringatan[0].pesan.contains("Biaya Administrasi"));
    assert_eq!(p.peringatan[0].baris, Some(2));
    assert!(!p.pesanan[0].total_cocok);

    let json = serde_json::Value::from(&p.peringatan[0]);
    assert_eq!(json["kode"], "angka_salah");
    assert_eq!(json["sheet"], "Income");
    assert_eq!(json["baris"], 2);
}

#[test]
fn data_pembeli_tidak_terbaca() {
    let mut j = judul();
    j.extend([T("Nama Pembeli"), T("No. Telepon"), T("Alamat Pengiriman")]);
    let mut b = pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0);
    b.extend([
        T("Rekaan Pembelinya"),
        T("081299990000"),
        T("Jalan Rekaan 17"),
    ]);
    let hasil = urai(&buku(&[("Income", vec![j.clone(), b.clone()])]));
    let ekspor = {
        j[1] = T("Status Pesanan");
        b[1] = T("Selesai");
        urai(&buku(&[("orders", vec![j, b])]))
    };
    let tampil = format!("{hasil:?}{ekspor:?}");
    for rahasia in ["Pembelinya", "81299990000", "Jalan Rekaan"] {
        assert!(!tampil.contains(rahasia), "{rahasia}: {tampil}");
    }
}

#[test]
fn ekspor_pesanan_terbaca() {
    let j = vec![
        T("No. Pesanan"),
        T("Status Pesanan"),
        T("Waktu Pesanan Dibuat"),
    ];
    let isi = buku(&[(
        "orders",
        vec![
            j,
            vec![T("SIM-0001"), T("Batal"), T("2026-12-02 08:39")],
            vec![T("SIM-0001"), T("Batal"), T("2026-12-02 08:39")],
            vec![T("x"), T("Selesai")],
        ],
    )]);
    let Laporan::Pesanan(baris, peringatan) = urai(&isi).unwrap() else {
        panic!("bukan ekspor pesanan");
    };
    assert_eq!(baris.len(), 1);
    assert_eq!(baris[0].nomor, "SIM-0001");
    assert_eq!(baris[0].status.as_deref(), Some("Batal"));
    assert_eq!(baris[0].dibuat, tgl("2026-12-02"));
    assert_eq!(peringatan[0].kode, "nomor_tidak_sah");
}

#[test]
fn kolom_wajib_hilang() {
    let isi = buku(&[("Income", vec![vec![T("Total Penghasilan")], vec![A(1.0)]])]);
    let galat = urai(&isi).unwrap_err();
    assert!(galat.to_string().contains("No. Pesanan"), "{galat}");

    let isi = buku(&[("Income", vec![vec![T("No. Pesanan")], vec![T("SIM-0001")]])]);
    assert_eq!(
        urai(&isi).unwrap_err(),
        GalatLaporan::KolomHilang("Total Penghasilan")
    );
}

#[test]
fn bukan_xlsx_dan_bom_zip_ditolak() {
    assert_eq!(
        urai(b"No. Pesanan,Total\nSIM-0001,1").unwrap_err(),
        GalatLaporan::BukanXlsx
    );
    assert_eq!(
        urai(&vec![0; 4 * 1024 * 1024 + 1]).unwrap_err(),
        GalatLaporan::TerlaluBesar
    );

    let bom = zip_nol(200);
    assert!(bom.len() < 4 * 1024 * 1024);
    assert_eq!(urai(&bom).unwrap_err(), GalatLaporan::TerlaluBesar);
    // Ukuran palsu lolos dari penjumlahan direktori, lalu gagal begitu pembacaan melewatinya.
    let bohong = palsukan_ukuran(bom, "xl/sharedStrings.xml", 10);
    assert_eq!(urai(&bohong).unwrap_err(), GalatLaporan::BukanXlsx);
    let sah = buku(&[("Income", vec![judul()])]);
    assert!(urai(&sah).is_ok());
    for nama in ["xl/sharedStrings.xml", "xl/worksheets/sheet1.xml"] {
        let bohong = palsukan_ukuran(sah.clone(), nama, 10);
        assert_eq!(
            urai(&bohong).unwrap_err(),
            GalatLaporan::BukanXlsx,
            "{nama}"
        );
    }
}

#[test]
fn batas_pesanan_dan_sheet() {
    let mut baris = vec![vec![T("No. Pesanan"), T("Status Pesanan")]];
    baris.extend((0..2001).map(|i| vec![A(f64::from(100_000 + i)), T("Selesai")]));
    assert_eq!(
        urai(&buku(&[("orders", baris)])).unwrap_err(),
        GalatLaporan::TerlaluBesar
    );

    let nama: Vec<String> = (0..31).map(|i| format!("S{i}")).collect();
    let banyak: Vec<_> = nama.iter().map(|n| (n.as_str(), vec![])).collect();
    assert_eq!(
        urai(&buku(&banyak)).unwrap_err(),
        GalatLaporan::TerlaluBesar
    );
}

#[test]
fn baris_sku_tidak_menggandakan() {
    // Dengan kolom jenis baris.
    let mut j = judul();
    j.push(T("Lihat Berdasarkan"));
    let baris = |total, harga, admin, jenis| {
        let mut b = pesanan(T("SIM-0001"), total, harga, admin);
        b.push(T(jenis));
        b
    };
    let p = satu_sheet(vec![
        j,
        baris(9000.0, 10000.0, -1000.0, "Order"),
        baris(0.0, 4000.0, 0.0, "Sku"),
        baris(0.0, 6000.0, 0.0, "Sku"),
    ]);
    assert_eq!(p.pesanan.len(), 1);
    assert_eq!(nilai(&p.pesanan[0], "Harga Produk"), Some(10000));
    assert!(p.peringatan.is_empty(), "{:?}", p.peringatan);

    // Tanpa kolom jenis: baris pertama sama dengan jumlah baris sesudahnya.
    let p = satu_sheet(vec![
        judul(),
        pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0),
        pesanan(T("SIM-0001"), 3600.0, 4000.0, -400.0),
        pesanan(T("SIM-0001"), 5400.0, 6000.0, -600.0),
    ]);
    assert_eq!(p.pesanan.len(), 1);
    assert_eq!(nilai(&p.pesanan[0], "Harga Produk"), Some(10000));
    assert!(p.pesanan[0].total_cocok);
    assert_eq!(kode(&p), ["baris_rincian_dilewati"]);

    // Selain itu dijumlahkan.
    let p = satu_sheet(vec![
        judul(),
        pesanan(T("SIM-0001"), 3600.0, 4000.0, -400.0),
        pesanan(T("SIM-0001"), 5400.0, 6000.0, -600.0),
    ]);
    assert_eq!(p.pesanan.len(), 1);
    assert_eq!(nilai(&p.pesanan[0], "Harga Produk"), Some(10000));
    assert_eq!(kode(&p), ["baris_dijumlahkan"]);
    assert!(p.peringatan[0].pesan.contains("SIM-0001"));
    assert!(!p.pesanan[0].total_cocok);
}

fn ajuan(mut baris: Vec<S>, pengajuan: &'static str) -> Vec<S> {
    baris[1] = T(pengajuan);
    baris
}

fn satu_ringkasan(p: &Penghasilan) {
    assert_eq!(p.pesanan.len(), 1, "{:?}", p.pesanan);
    assert_eq!(nilai(&p.pesanan[0], "Total Penghasilan"), Some(9000));
    assert!(p.pesanan[0].total_cocok);
}

#[test]
fn sku_beda_pengajuan_tidak_menggandakan() {
    let p = satu_sheet(vec![
        judul(),
        ajuan(pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0), "-"),
        ajuan(pesanan(T("SIM-0001"), 3600.0, 4000.0, -400.0), "PJ-1"),
        ajuan(pesanan(T("SIM-0001"), 5400.0, 6000.0, -600.0), "-"),
    ]);
    satu_ringkasan(&p);
    assert_eq!(p.pesanan[0].no_pengajuan, "PJ-1");
}

#[test]
fn sku_tanpa_tanggal_tidak_menggandakan() {
    let mut a = pesanan(T("SIM-0001"), 3600.0, 4000.0, -400.0);
    let mut b = pesanan(T("SIM-0001"), 5400.0, 6000.0, -600.0);
    (a[3], b[3]) = (K, T("-"));
    let p = satu_sheet(vec![
        judul(),
        pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0),
        a,
        b,
    ]);
    satu_ringkasan(&p);
    assert_eq!(p.pesanan[0].dilepas, tgl("2026-12-10"));
}

#[test]
fn pembulatan_rincian_ditoleransi() {
    let sku = || pesanan(T("SIM-0001"), 3000.0, 3333.0, -333.0);
    let p = satu_sheet(vec![
        judul(),
        pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0),
        sku(),
        sku(),
        sku(),
    ]);
    satu_ringkasan(&p);
}

#[test]
fn ringkasan_beda_dengan_rincian_ditandai() {
    let mut j = judul();
    j.push(T("Ongkir Dibayar Pembeli"));
    let mut ringkasan = pesanan(T("SIM-0001"), 9500.0, 10000.0, -1000.0);
    ringkasan.push(A(500.0));
    let p = satu_sheet(vec![
        j,
        ringkasan,
        pesanan(T("SIM-0001"), 3600.0, 4000.0, -400.0),
        pesanan(T("SIM-0001"), 5400.0, 6000.0, -600.0),
    ]);
    assert_eq!(kode(&p), ["baris_dijumlahkan"]);
    assert!(!p.pesanan[0].total_cocok);
}

/// Batasnya longgar; kode lama butuh puluhan detik.
fn cepat(isi: &[u8]) -> Result<Laporan, GalatLaporan> {
    assert!(isi.len() < 4 * 1024 * 1024, "{}", isi.len());
    let mulai = std::time::Instant::now();
    let hasil = urai(isi);
    assert!(mulai.elapsed().as_secs() < 10, "{:?}", mulai.elapsed());
    hasil
}

#[test]
fn teks_raksasa_berulang_tidak_menghabiskan_cpu() {
    let mut j = judul();
    j.push(T("Biaya Ajaib"));
    let mut baris = vec![j];
    for _ in 0..2000 {
        let mut b = pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0);
        b.push(T("RAKSASA"));
        baris.push(b);
    }
    let isi = ganti_isi(&buku(&[("Income", baris)]), "xl/sharedStrings.xml", |xml| {
        let raksasa = format!("<t xml:space=\"preserve\">{}</t>", " ".repeat(10 << 20));
        assert!(xml.contains("<t>RAKSASA</t>"));
        xml.replace("<t>RAKSASA</t>", &raksasa)
    });
    assert!(cepat(&isi).is_ok());
}

#[test]
fn kolom_judul_terlalu_banyak_ditolak() {
    let mut j = judul();
    j.resize_with(1000, || T("Lain"));
    let mut baris = vec![j];
    baris.extend((0..40_000).map(|_| vec![T("SIM-0001")]));
    let galat = cepat(&buku(&[("Income", baris)])).unwrap_err();
    assert_eq!(galat, GalatLaporan::TerlaluBanyakKolom);
}

#[test]
fn berhenti_di_pesanan_ke_2001() {
    let mut baris = vec![judul()];
    baris.extend((0..2001).map(|i| pesanan(A(f64::from(100_000 + i)), 1.0, 1.0, 0.0)));
    // Sheet kedua sengaja cacat: tidak boleh sampai dibaca.
    let isi = buku(&[
        ("Penghasilan - 1", baris),
        ("Penghasilan - 2", vec![vec![T("No. Pesanan")]]),
    ]);
    assert_eq!(urai(&isi).unwrap_err(), GalatLaporan::TerlaluBesar);
}

#[test]
fn sel_kosong_ikut_dihitung() {
    let isi = ganti_isi(
        &buku(&[("Income", vec![judul()])]),
        "xl/worksheets/sheet1.xml",
        |xml| {
            let kosong = format!("<row r=\"2\">{}</row></sheetData>", "<c/>".repeat(500_001));
            xml.replace("</sheetData>", &kosong)
        },
    );
    assert_eq!(cepat(&isi).unwrap_err(), GalatLaporan::TerlaluBesar);
}

#[test]
fn kolom_asing_angka_rusak_tetap_diperingatkan() {
    for sel in [A(-500.5), T("1.234,50"), T("-500,5"), T("Rp 1.234,50")] {
        let mut j = judul();
        j.extend([T("Biaya Ajaib"), T("Tanggal Lain")]);
        let mut b = pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0);
        b.extend([sel, T("2026-12-02")]);
        let p = satu_sheet(vec![j, b]);
        assert_eq!(kode(&p), ["kolom_tidak_dikenal"]);
        assert!(p.peringatan[0].pesan.contains("Biaya Ajaib"));
    }
}

#[test]
fn tahun_tanggal_di_luar_rentang_ditolak() {
    for sel in [
        T("1999-12-31"),
        T("2101-01-01"),
        T("262000-01-01"),
        A(2_958_465.0),
    ] {
        let mut b = pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0);
        b[2] = sel;
        let p = satu_sheet(vec![judul(), b]);
        assert_eq!(p.pesanan[0].dibuat, None);
        assert_eq!(kode(&p), ["tanggal_salah"]);
    }
    let mut b = pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0);
    b[2] = T("2100-12-31");
    b[3] = T("2000-01-01");
    let p = satu_sheet(vec![judul(), b]);
    assert_eq!(p.pesanan[0].dibuat, tgl("2100-12-31"));
    assert!(p.peringatan.is_empty());
}

#[test]
fn kolom_tanggal_hilang_diperingatkan() {
    let p = satu_sheet(vec![
        vec![T("No. Pesanan"), T("Total Penghasilan"), T("Harga Produk")],
        vec![T("SIM-0001"), A(5.0), A(5.0)],
    ]);
    assert_eq!(kode(&p), ["kolom_hilang", "kolom_hilang"]);
    let pesan: String = p.peringatan.iter().map(|w| w.pesan.as_str()).collect();
    assert!(pesan.contains("Waktu Pesanan Dibuat") && pesan.contains("Tanggal Dana Dilepaskan"));
    assert!(p.pesanan[0].total_cocok);
}

#[test]
fn penyesuaian_dilewati_menandai_pesanan() {
    let judul_adj = [
        "No.",
        "Tanggal Penyesuaian",
        "Tipe Penyesuaian",
        "Alasan",
        "Biaya Penyesuaian",
        "No. Pesanan",
    ];
    for (tipe, jumlah) in [(K, A(-500.0)), (T("Ongkir"), T("1.234,50"))] {
        let p = penghasilan(&buku(&[
            (
                "Income",
                vec![judul(), pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0)],
            ),
            (
                "Adjustment",
                vec![
                    judul_adj.map(T).to_vec(),
                    vec![A(1.0), T("2026-12-11"), tipe, K, jumlah, T("SIM-0001")],
                ],
            ),
        ]));
        assert!(p.penyesuaian.is_empty());
        assert!(!p.pesanan[0].total_cocok, "{:?}", p.peringatan);
    }
}

#[test]
fn nomor_pengajuan_angka_terlalu_besar_diperingatkan() {
    let mut b = pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0);
    b[1] = A(26122800012345678.0);
    let p = satu_sheet(vec![judul(), b]);
    assert_eq!(kode(&p), ["nomor_tidak_utuh"]);
    assert_eq!(p.pesanan[0].no_pengajuan, "");
    assert!(!p.pesanan[0].total_cocok);
}

#[test]
fn kompensasi_dan_biaya_layanan() {
    let mut j = judul();
    j.extend([
        T("Kompensasi"),
        T("Biaya Layanan"),
        T("Biaya Layanan Promo XTRA"),
        T("Kode Pos"),
    ]);
    let mut b = pesanan(T("SIM-0001"), 8700.0, 10000.0, -1000.0);
    b.extend([A(5000.0), A(-200.0), A(-100.0), T("16680")]);
    let p = satu_sheet(vec![j, b]);
    let baris = &p.pesanan[0];
    assert_eq!(nilai(baris, "Kompensasi"), Some(5000));
    assert_eq!(nilai(baris, "Biaya Layanan"), Some(-200));
    assert_eq!(nilai(baris, "Biaya Layanan Promo XTRA"), Some(-100));
    assert!(baris.total_cocok);
    assert_eq!(kode(&p), ["kolom_tidak_dikenal"]);
}

#[test]
fn sku_di_sheet_lanjutan_tidak_menggandakan() {
    let mut j = judul();
    j.push(T("Lihat Berdasarkan"));
    let mut order = pesanan(T("SIM-0001"), 9000.0, 10000.0, -1000.0);
    order.push(T("Order"));
    let mut lain = pesanan(T("SIM-0002"), 900.0, 1000.0, -100.0);
    lain.push(T("Sku"));
    let sku = |total, harga, admin| {
        let mut b = pesanan(T("SIM-0001"), total, harga, admin);
        b.push(T("Sku"));
        b
    };
    let p = penghasilan(&buku(&[
        ("Penghasilan - 1", vec![j.clone(), order, lain]),
        (
            "Penghasilan - 2",
            vec![j, sku(3600.0, 4000.0, -400.0), sku(5400.0, 6000.0, -600.0)],
        ),
    ]));
    let b: Vec<_> = p.pesanan.iter().filter(|b| b.nomor == "SIM-0001").collect();
    assert_eq!(b.len(), 1);
    assert_eq!(
        nilai(b[0], "Total Penghasilan"),
        Some(9000),
        "{:?}",
        p.peringatan
    );
}

#[test]
fn peringatan_rincian_digabung() {
    let mut baris = vec![judul()];
    for i in 0..250 {
        let nomor = A(f64::from(100_000 + i));
        baris.push(pesanan(nomor.clone(), 10.0, 10.0, 0.0));
        baris.push(pesanan(nomor, 10.0, 10.0, 0.0));
    }
    baris.push(pesanan(T("SIM-0001"), 30.0, 30.0, 0.0));
    baris.push(pesanan(T("SIM-0001"), 40.0, 40.0, 0.0));
    let p = satu_sheet(baris);
    assert_eq!(kode(&p), ["baris_dijumlahkan", "baris_rincian_dilewati"]);
    assert!(p.peringatan[1].pesan.contains("250"));
}

#[tokio::test]
async fn kolom_terlalu_banyak_punya_pesan_sendiri() {
    use axum::response::IntoResponse;
    let balasan = Galat::from(GalatLaporan::TerlaluBanyakKolom).into_response();
    assert_eq!(balasan.status(), 413);
    let isi = axum::body::to_bytes(balasan.into_body(), 4096)
        .await
        .unwrap();
    let isi: serde_json::Value = serde_json::from_slice(&isi).unwrap();
    assert_eq!(isi["kode"], "berkas_terlalu_besar");
    assert_eq!(
        isi["pesan"],
        "Kolomnya terlalu banyak. Unggah laporan asli dari Seller Centre tanpa kolom tambahan."
    );
}

/// Laporan asli terbesar yang diterima: 2.000 pesanan, dua baris SKU per pesanan, semua kolom.
#[test]
fn laporan_2000_pesanan_masih_diterima() {
    let mut kepala = judul();
    let tambahan: Vec<String> = (0..45).map(|i| format!("Biaya Lain {i}")).collect();
    let mut baris = vec![];
    for i in 0..2000 {
        let nomor = f64::from(2_412_000_000u32 + i);
        for _ in 0..3 {
            let mut b = pesanan(A(nomor), 9000.0, 10000.0, -1000.0);
            b.extend((0..45).map(|_| A(-12345.0)));
            baris.push(b);
        }
    }
    kepala.extend(
        tambahan
            .iter()
            .map(|n| T(Box::leak(n.clone().into_boxed_str()))),
    );
    baris.insert(0, kepala);
    let isi = buku(&[
        ("Summary", vec![]),
        ("Income", baris),
        ("Adjustment", vec![]),
    ]);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&isi[..])).unwrap();
    let dibuka: u64 = (0..zip.len())
        .map(|i| zip.by_index_raw(i).unwrap().size())
        .sum();
    let mulai = std::time::Instant::now();
    urai(&isi).unwrap();
    eprintln!(
        "2000 pesanan: {} byte, dibuka {dibuka} byte, {:?}",
        isi.len(),
        mulai.elapsed()
    );
}

/// `n` sheet yang semuanya menunjuk satu berkas sheet berisi `mega` MB baris kosong.
fn sheet_kembar(n: usize, mega: usize) -> Vec<u8> {
    let nama: Vec<String> = (0..n).map(|i| format!("S{i}")).collect();
    let banyak: Vec<_> = nama.iter().map(|n| (n.as_str(), vec![])).collect();
    let mut isi = ganti_isi(&buku(&banyak), "xl/_rels/workbook.xml.rels", |mut xml| {
        for i in 2..=n {
            xml = xml.replace(&format!("sheet{i}.xml"), "sheet1.xml");
        }
        xml
    });
    isi = ganti_isi(&isi, "xl/worksheets/sheet1.xml", |xml| {
        assert!(xml.contains("<sheetData/>"));
        let kosong = "<row/>".repeat((mega << 20) / 6);
        xml.replace("<sheetData/>", &format!("<sheetData>{kosong}</sheetData>"))
    });
    isi
}

#[test]
fn sheet_kembar_ditolak_cepat() {
    // 30 sheet ditolak dari jumlahnya; 10 sheet baru ditolak sesudah pembacaan ulangnya melewati
    // batas, dan build uji (tanpa optimasi) membaca 30 MB dalam beberapa detik.
    for (n, mega, batas) in [(30, 5, 2.0), (10, 5, 15.0)] {
        let isi = sheet_kembar(n, mega);
        assert!(isi.len() < 4 * 1024 * 1024);
        let mulai = std::time::Instant::now();
        let galat = urai(&isi).err();
        let lama = mulai.elapsed();
        eprintln!("{n} sheet kembar {mega} MB: {galat:?} {lama:?}");
        assert_eq!(galat, Some(GalatLaporan::TerlaluBesar), "{n} sheet");
        assert!(lama.as_secs_f64() < batas, "{lama:?}");
    }
}
