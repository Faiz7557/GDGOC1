mod bersama;
#[path = "bersama/xlsx.rs"]
#[allow(dead_code)]
mod xlsx;

use axum::{Router, body::Body, http::Request};
use bersama::{keadaan, minta_lengkap};
use penagih_hak::aplikasi;
use serde_json::Value;
use sqlx::{AssertSqlSafe, PgPool};
use std::time::Instant;
use tower::ServiceExt;
use xlsx::*;

const HOST: (&str, &str) = ("host", "app.test");
const ASAL: (&str, &str) = ("origin", "https://app.test");

async fn ruang_baru(app: &Router) -> String {
    let (kode, header, _) = minta_lengkap(app.clone(), "GET", "/api/ruang", &[], "").await;
    assert_eq!(kode, 200);
    let cookie = header["set-cookie"].to_str().unwrap();
    cookie.split(';').next().unwrap().to_string()
}

async fn kirim(app: &Router, cookie: &str, metode: &str, rute: &str) -> (u16, Value) {
    let header = [HOST, ASAL, ("cookie", cookie)];
    let (kode, _, badan) = minta_lengkap(app.clone(), metode, rute, &header, "").await;
    (kode, badan)
}

async fn unggah(app: &Router, cookie: &str, nama: &str, isi: &[u8]) -> (u16, Value) {
    let mut badan = format!(
        "--BATAS\r\nContent-Disposition: form-data; name=\"berkas\"; filename=\"{nama}\"\r\n\r\n"
    )
    .into_bytes();
    badan.extend_from_slice(isi);
    badan.extend_from_slice(b"\r\n--BATAS--\r\n");
    let permintaan = Request::builder()
        .method("POST")
        .uri("/api/laporan")
        .header(HOST.0, HOST.1)
        .header(ASAL.0, ASAL.1)
        .header("cookie", cookie)
        .header("content-type", "multipart/form-data; boundary=BATAS")
        .body(Body::from(badan))
        .unwrap();
    let balasan = app.clone().oneshot(permintaan).await.unwrap();
    let kode = balasan.status().as_u16();
    let badan = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    (kode, serde_json::from_slice(&badan).unwrap_or(Value::Null))
}

async fn angka(db: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(sql.to_string()))
        .fetch_one(db)
        .await
        .unwrap()
}

async fn teks(db: &PgPool, sql: &str) -> String {
    sqlx::query_scalar(AssertSqlSafe(sql.to_string()))
        .fetch_one(db)
        .await
        .unwrap()
}

async fn jumlah_baris(db: &PgPool) -> [i64; 5] {
    let mut hasil = [0; 5];
    let tabel = [
        "laporan",
        "pesanan",
        "komponen",
        "penyesuaian",
        "selisih_ongkir",
    ];
    for (n, t) in hasil.iter_mut().zip(tabel) {
        *n = angka(db, &format!("SELECT count(*) FROM {t}")).await;
    }
    hasil
}

const JUDUL: [&str; 6] = [
    "No. Pesanan",
    "Waktu Pesanan Dibuat",
    "Tanggal Dana Dilepaskan",
    "Total Penghasilan",
    "Ongkos Kirim Pengembalian Barang",
    "Biaya Administrasi",
];

fn retur(nomor: &'static str, total: f64, ongkir: f64) -> Vec<S> {
    vec![
        T(nomor),
        T("2026-12-02"),
        T("2026-12-10"),
        A(total),
        A(ongkir),
        K,
    ]
}

/// Laporan penghasilan berperiode, dengan dua baris penyesuaian yang isinya sama.
fn laporan(dari: &'static str, sampai: &'static str, pesanan: Vec<Vec<S>>) -> Vec<u8> {
    let mut income = vec![JUDUL.map(T).to_vec()];
    income.extend(pesanan);
    let sesuai = || {
        vec![
            A(1.0),
            T("2026-12-11"),
            T("Penyesuaian"),
            T("Kompensasi"),
            A(5000.0),
            T("SIM-1001"),
        ]
    };
    let judul = [
        "No.",
        "Tanggal Penyesuaian",
        "Tipe Penyesuaian",
        "Alasan",
        "Biaya Penyesuaian",
        "No. Pesanan",
    ];
    buku(&[
        (
            "Summary",
            vec![vec![T("Dari"), T(dari)], vec![T("ke"), T(sampai)]],
        ),
        ("Income", income),
        (
            "Adjustment",
            vec![judul.map(T).to_vec(), sesuai(), sesuai()],
        ),
    ])
}

fn mingguan() -> Vec<u8> {
    laporan(
        "2026-12-07",
        "2026-12-13",
        vec![retur("SIM-1001", -1953000.0, -1953000.0)],
    )
}

fn bulanan() -> Vec<u8> {
    laporan(
        "2026-12-01",
        "2026-12-31",
        vec![
            retur("SIM-1001", -1953000.0, -1953000.0),
            retur("SIM-1005", -24000.0, -24000.0),
        ],
    )
}

fn ekspor(baris: &[(&'static str, &'static str)]) -> Vec<u8> {
    let mut isi = vec![vec![
        T("No. Pesanan"),
        T("Status Pesanan"),
        T("Waktu Pesanan Dibuat"),
    ]];
    for (nomor, status) in baris {
        isi.push(vec![T(nomor), T(status), T("2026-11-30 10:00")]);
    }
    buku(&[("orders", isi)])
}

#[sqlx::test]
async fn laporan_tumpang_tindih_tidak_ganda(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (kode, satu) = unggah(&app, &cookie, "minggu.xlsx", &mingguan()).await;
    assert_eq!(kode, 200, "{satu}");
    assert_eq!(satu["dilewati"], 0);
    assert_eq!(satu["penyesuaian"], 2);
    let (kode, dua) = unggah(&app, &cookie, "bulan.xlsx", &bulanan()).await;
    assert_eq!(kode, 200, "{dua}");
    // Dua komponen SIM-1001 dan dua penyesuaian sudah dimiliki laporan pertama (R16).
    assert_eq!(dua["dilewati"], 4);
    assert_eq!(dua["komponen"], 2);
    let ongkir = "SELECT sum(jumlah)::bigint FROM komponen k JOIN pesanan p ON p.id = k.pesanan_id
                  WHERE p.nomor = 'SIM-1001' AND k.nama = 'Ongkos Kirim Pengembalian Barang'";
    assert_eq!(angka(&db, ongkir).await, -1953000);
    assert_eq!(jumlah_baris(&db).await, [2, 2, 4, 2, 0]);
    assert_eq!(teks(&db, "SELECT mode FROM ruang").await, "sendiri");

    let id = satu["id"].as_str().unwrap();
    let (kode, badan) = kirim(&app, &cookie, "DELETE", &format!("/api/laporan/{id}")).await;
    assert_eq!(kode, 200, "{badan}");
    assert_eq!(badan["peringatan"][0]["kode"], "periode_tumpang_tindih");
    // Pesanan yang kasusnya sudah ada tetap tinggal walau angkanya terhapus.
    assert_eq!(jumlah_baris(&db).await, [1, 2, 2, 0, 0]);
}

#[sqlx::test]
async fn berkas_sama_ditolak_sopan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let berkas = mingguan();
    assert_eq!(unggah(&app, &cookie, "a.xlsx", &berkas).await.0, 200);
    let sebelum = jumlah_baris(&db).await;
    let (kode, badan) = unggah(&app, &cookie, "b.xlsx", &berkas).await;
    assert_eq!((kode, &badan["kode"]), (409, &"laporan_ganda".into()));
    assert_eq!(badan["pesan"], "Laporan ini sudah masuk.");
    assert_eq!(jumlah_baris(&db).await, sebelum);
}

#[sqlx::test]
async fn status_dari_ekspor_pesanan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let status = "SELECT status || ' ' || dibuat_pada || ' ' || total_cocok FROM pesanan
                  WHERE ruang_id = (SELECT id FROM ruang WHERE mode = 'sendiri' ORDER BY dibuat DESC LIMIT 1)
                  AND nomor = 'SIM-1001'";
    // Total salah di laporan pertama harus bertahan walau laporan kedua cocok.
    let salah = laporan(
        "2026-12-07",
        "2026-12-13",
        vec![retur("SIM-1001", 1.0, -5.0)],
    );
    let ekspor = ekspor(&[("SIM-1001", "Batal"), ("SIM-1001", "Batal")]);
    for urutan in [[&ekspor, &salah, &bulanan()], [&salah, &bulanan(), &ekspor]] {
        let cookie = ruang_baru(&app).await;
        for (i, berkas) in urutan.into_iter().enumerate() {
            let (kode, badan) = unggah(&app, &cookie, &format!("{i}.xlsx"), berkas).await;
            assert_eq!(kode, 200, "{badan}");
        }
        assert_eq!(teks(&db, status).await, "Batal 2026-11-30 false");
    }
}

fn banyak(n: usize) -> Vec<u8> {
    let judul = [
        "No. Pesanan",
        "Waktu Pesanan Dibuat",
        "Tanggal Dana Dilepaskan",
        "Total Penghasilan",
        "Harga Produk",
        "Ongkir Dibayar Pembeli",
        "Ongkos Kirim yang Dibayarkan ke Jasa Kirim",
        "Voucher disponsor oleh Penjual",
        "Biaya Administrasi",
        "Biaya Proses Pesanan",
        "Biaya Layanan",
        "PPh 22",
    ];
    let mut isi = vec![judul.map(T).to_vec()];
    for i in 0..n {
        let mut baris = vec![
            T(format!("UJI-{i:05}").leak()),
            T("2026-12-02"),
            T("2026-12-10"),
        ];
        baris.extend(
            [
                87500.0, 100000.0, 9000.0, -9000.0, -2000.0, -8000.0, -1250.0, -1000.0, -250.0,
            ]
            .map(A),
        );
        isi.push(baris);
    }
    buku(&[("Income", isi)])
}

#[sqlx::test]
async fn dua_ribu_pesanan_di_bawah_sepuluh_detik(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let berkas = banyak(2000);
    let mulai = Instant::now();
    let (kode, badan) = unggah(&app, &cookie, "banyak.xlsx", &berkas).await;
    let lama = mulai.elapsed();
    println!("impor 2.000 pesanan: {lama:?}, {} byte", berkas.len());
    assert_eq!(kode, 200, "{badan}");
    assert_eq!(badan["pesanan"], 2000);
    assert_eq!(angka(&db, "SELECT count(*) FROM komponen").await, 18000);
    assert!(lama.as_secs() < 10, "{lama:?}");
}

#[sqlx::test]
async fn pesanan_ke_2001_ditolak(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (kode, badan) = unggah(&app, &cookie, "banyak.xlsx", &banyak(2001)).await;
    assert_eq!(
        (kode, &badan["kode"]),
        (413, &"berkas_terlalu_besar".into())
    );
    let pesan = badan["pesan"].as_str().unwrap();
    assert!(pesan.contains("Unduh per minggu"), "{pesan}");
    assert_eq!(jumlah_baris(&db).await, [0; 5]);
    assert_eq!(teks(&db, "SELECT mode FROM ruang").await, "kosong");
}

#[sqlx::test]
async fn berkas_salah_dijawab_dengan_perbaikan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (kode, badan) = unggah(&app, &cookie, "a.xlsx", b"bukan xlsx").await;
    assert_eq!((kode, &badan["kode"]), (400, &"berkas_bukan_xlsx".into()));

    let tanpa_status = buku(&[("orders", vec![vec![T("No. Pesanan")]])]);
    let (kode, badan) = unggah(&app, &cookie, "a.xlsx", &tanpa_status).await;
    assert_eq!((kode, &badan["kode"]), (400, &"kolom_hilang".into()));
    let pesan = badan["pesan"].as_str().unwrap();
    assert!(pesan.contains("Status Pesanan"), "{pesan}");
    assert!(pesan.contains("Seller Centre"), "{pesan}");

    // 3 MB lolos batas bawaan axum 2 MB; 5 MB ditolak dengan badan JSON.
    let (kode, _) = unggah(&app, &cookie, "a.xlsx", &vec![0; 3 << 20]).await;
    assert_eq!(kode, 400);
    let (kode, badan) = unggah(&app, &cookie, "a.xlsx", &vec![0; 5 << 20]).await;
    assert_eq!(
        (kode, &badan["kode"]),
        (413, &"berkas_terlalu_besar".into())
    );

    let (kode, badan) = kirim(&app, &cookie, "POST", "/api/laporan").await;
    assert_eq!((kode, &badan["kode"]), (400, &"masukan_salah".into()));
}

#[sqlx::test]
async fn toko_contoh_bisa_diulang(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (kode, badan) = kirim(&app, &cookie, "POST", "/api/ruang/contoh").await;
    assert_eq!(kode, 200, "{badan}");
    let sekali = jumlah_baris(&db).await;
    sqlx::query("UPDATE ruang SET ai_nusd = 7")
        .execute(&db)
        .await
        .unwrap();
    // Unggahan di ruang contoh tidak mengubah mode, dan ikut terhapus saat diulang.
    let (kode, badan) = unggah(&app, &cookie, "a.xlsx", &ekspor(&[("UJI-0001", "Batal")])).await;
    assert_eq!(kode, 200, "{badan}");
    assert_eq!(teks(&db, "SELECT mode FROM ruang").await, "contoh");

    let (kode, badan) = kirim(&app, &cookie, "POST", "/api/ruang/contoh").await;
    assert_eq!(kode, 200, "{badan}");
    assert_eq!(badan["mode"], "contoh");
    assert_eq!(badan["hari_ini"], "2026-12-28");
    assert_eq!(jumlah_baris(&db).await, sekali);
    assert_eq!(sekali[0], 3);
    assert_eq!(sekali[1], 15);
    assert_eq!(
        angka(&db, "SELECT count(*) FROM dokumen WHERE asal = 'contoh'").await,
        8
    );
    assert_eq!(angka(&db, "SELECT ai_nusd FROM ruang").await, 7);
    assert_eq!(
        teks(&db, "SELECT mode || ' ' || hari_simulasi FROM ruang").await,
        "contoh 2026-12-28"
    );
    assert_eq!(
        angka(&db, "SELECT count(*) FROM pesanan WHERE NOT total_cocok").await,
        0
    );
    assert_eq!(
        angka(&db, "SELECT count(*) FROM laporan WHERE peringatan <> '[]'").await,
        0
    );

    // Kunci jawaban TRD bagian 9.
    let komponen = "SELECT string_agg(substr(p.nomor, 5) || ':' || k.jumlah, ' ' ORDER BY p.nomor)
                    FROM komponen k JOIN pesanan p ON p.id = k.pesanan_id WHERE k.nama = ";
    for (nama, harap) in [
        (
            "Ongkos Kirim Pengembalian Barang",
            "1001:-1953000 1005:-24000 1006:-33892 1008:-28500 1010:-19000",
        ),
        ("Kompensasi", "1002:214400"),
        ("Jumlah Pengembalian Dana ke Pembeli", "1011:-50000"),
        ("PPh 22", "1012:-12500 1013:-15000 1014:-10000"),
    ] {
        assert_eq!(teks(&db, &format!("{komponen}'{nama}'")).await, harap);
    }
    let biaya = format!(
        "{komponen}'Biaya Administrasi' AND p.nomor IN ('SIM-1003', 'SIM-1004', 'SIM-1011')"
    );
    assert_eq!(
        teks(&db, &biaya).await,
        "1003:-41250 1004:-18900 1011:-12000"
    );
    assert_eq!(
        teks(
            &db,
            "SELECT string_agg(nomor, ' ' ORDER BY nomor) FROM pesanan WHERE status = 'Batal'"
        )
        .await,
        "SIM-1003 SIM-1004"
    );
    assert_eq!(
        teks(
            &db,
            "SELECT string_agg(concat_ws(' ', nomor_pesanan, tanggal, jumlah), '; ' ORDER BY tanggal)
             FROM penyesuaian"
        )
        .await,
        "2026-08-20 22500; SIM-1004 2026-12-18 18900"
    );
    assert_eq!(
        teks(
            &db,
            "SELECT string_agg(concat_ws(' ', p.nomor, s.estimasi, s.aktual, p.dibuat_pada), '; ' ORDER BY p.nomor)
             FROM selisih_ongkir s JOIN pesanan p ON p.id = s.pesanan_id"
        )
        .await,
        "SIM-1007 12000 36000 2026-12-02; SIM-1009 15000 60000 2026-11-12"
    );
    assert_eq!(
        angka(
            &db,
            "SELECT count(*) FROM laporan WHERE dari = '2026-08-01' AND sampai = '2026-09-30'"
        )
        .await,
        1
    );

    let (kode, data) = kirim(&app, &cookie, "GET", "/api/data").await;
    assert_eq!(kode, 200, "{data}");
    assert_eq!(data["laporan"].as_array().unwrap().len(), 3);
    assert_eq!(data["pesan"].as_array().unwrap().len(), 8);
    assert_eq!(data["pesan"][0]["tanggal"], "2026-12-08");
    // Kolom data pembeli ada di berkas contoh, tetapi tidak boleh terbaca.
    let semua = "SELECT coalesce((SELECT string_agg(k::text, '') FROM komponen k), '')
                 || (SELECT string_agg(p::text, '') FROM pesanan p)";
    assert!(!teks(&db, semua).await.contains("rekaan"));
}

#[sqlx::test]
async fn toko_contoh_ditolak_di_ruang_sendiri(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    assert_eq!(unggah(&app, &cookie, "a.xlsx", &mingguan()).await.0, 200);
    let sebelum = jumlah_baris(&db).await;
    let (kode, badan) = kirim(&app, &cookie, "POST", "/api/ruang/contoh").await;
    assert_eq!((kode, &badan["kode"]), (409, &"status_tidak_sah".into()));
    assert_eq!(jumlah_baris(&db).await, sebelum);
}

#[sqlx::test]
async fn ruang_lain_tidak_bisa_hapus_laporan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let pemilik = ruang_baru(&app).await;
    let (_, badan) = unggah(&app, &pemilik, "a.xlsx", &mingguan()).await;
    let rute = format!("/api/laporan/{}", badan["id"].as_str().unwrap());
    let lain = ruang_baru(&app).await;
    let (kode, badan) = kirim(&app, &lain, "DELETE", &rute).await;
    assert_eq!((kode, &badan["kode"]), (404, &"tidak_ada".into()));
    assert_eq!(
        kirim(&app, &lain, "DELETE", "/api/laporan/abc").await.0,
        404
    );
    assert_eq!(jumlah_baris(&db).await[0], 1);
    let (_, data) = kirim(&app, &lain, "GET", "/api/data").await;
    assert_eq!(data["laporan"].as_array().unwrap().len(), 0);
    assert_eq!(kirim(&app, &pemilik, "DELETE", &rute).await.0, 200);
    assert_eq!(jumlah_baris(&db).await[0], 0);
}

/// Laporan penghasilan satu pesanan dengan kolom bebas, tanpa periode.
fn satu_pesanan(kolom: &[(&'static str, f64)]) -> Vec<u8> {
    let mut judul = vec![T("No. Pesanan"), T("Tanggal Dana Dilepaskan")];
    let mut baris = vec![T("SIM-1001"), T("2026-12-10")];
    for &(nama, nilai) in kolom {
        judul.push(T(nama));
        baris.push(A(nilai));
    }
    buku(&[("Income", vec![judul, baris])])
}

fn selisih(aktual: f64) -> Vec<u8> {
    let judul = [
        "No. Pesanan",
        "Estimasi Ongkos Kirim",
        "Ongkos Kirim yang Dibayarkan",
    ];
    buku(&[
        (
            "Income",
            vec![JUDUL.map(T).to_vec(), retur("SIM-1001", -100.0, -100.0)],
        ),
        (
            "Shipping Fee Discrepancy",
            vec![
                judul.map(T).to_vec(),
                vec![T("SIM-1001"), A(1000.0), A(aktual)],
            ],
        ),
    ])
}

async fn harus_masuk(app: &Router, cookie: &str, nama: &str, isi: &[u8]) -> Value {
    let (kode, badan) = unggah(app, cookie, nama, isi).await;
    assert_eq!(kode, 200, "{badan}");
    badan
}

async fn hapus_laporan(app: &Router, cookie: &str, masuk: &Value) -> Value {
    let rute = format!("/api/laporan/{}", masuk["id"].as_str().unwrap());
    let (kode, badan) = kirim(app, cookie, "DELETE", &rute).await;
    assert_eq!(kode, 200, "{badan}");
    badan
}

fn peringatan<'a>(badan: &'a Value, kode: &str) -> &'a Value {
    let semua = badan["peringatan"].as_array().unwrap();
    let ketemu = semua.iter().find(|w| w["kode"] == kode);
    ketemu.unwrap_or_else(|| panic!("tanpa {kode}: {badan}"))
}

const COCOK: &str = "SELECT count(*) FROM pesanan WHERE total_cocok";

#[sqlx::test]
async fn laporan_bertentangan_ditandai(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let a = satu_pesanan(&[
        ("Total Penghasilan", -100.0),
        ("Ongkos Kirim Pengembalian Barang", -100.0),
    ]);
    let b = satu_pesanan(&[
        ("Total Penghasilan", 0.0),
        ("Ongkos Kirim Pengembalian Barang", -100.0),
        ("Pengembalian Biaya Kirim", 100.0),
    ]);
    for (lama, baru) in [(&a, &b), (&b, &a)] {
        let cookie = ruang_baru(&app).await;
        harus_masuk(&app, &cookie, "lama.xlsx", lama).await;
        let sebelum = jumlah_baris(&db).await[2];
        let badan = harus_masuk(&app, &cookie, "baru.xlsx", baru).await;
        assert_eq!(badan["komponen"], 0, "{badan}");
        let w = peringatan(&badan, "angka_bertentangan");
        let pesan = w["pesan"].as_str().unwrap();
        assert!(pesan.contains("SIM-1001"), "{pesan}");
        assert_eq!(jumlah_baris(&db).await[2], sebelum);
        let (_, data) = kirim(&app, &cookie, "GET", "/api/data").await;
        assert_eq!(data["laporan"][1]["peringatan"], badan["peringatan"]);
    }
    assert_eq!(angka(&db, COCOK).await, 0);
}

#[sqlx::test]
async fn selisih_bertentangan_ditandai(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    harus_masuk(&app, &cookie, "a.xlsx", &selisih(3000.0)).await;
    assert_eq!(angka(&db, COCOK).await, 1);
    let badan = harus_masuk(&app, &cookie, "b.xlsx", &selisih(4000.0)).await;
    peringatan(&badan, "angka_bertentangan");
    assert_eq!(angka(&db, COCOK).await, 0);
}

#[sqlx::test]
async fn peringatan_hapus_tanpa_periode_dan_bukan_ekspor(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let ekspor = harus_masuk(&app, &cookie, "e.xlsx", &ekspor(&[("SIM-1001", "Batal")])).await;
    let berperiode = harus_masuk(&app, &cookie, "m.xlsx", &mingguan()).await;
    let tanpa = satu_pesanan(&[("Total Penghasilan", 5.0), ("Harga Produk", 5.0)]);
    let tanpa = harus_masuk(&app, &cookie, "t.xlsx", &tanpa).await;
    let badan = hapus_laporan(&app, &cookie, &ekspor).await;
    assert_eq!(badan["peringatan"], Value::Array(vec![]));
    // Periode yang dihapus kosong.
    let badan = hapus_laporan(&app, &cookie, &tanpa).await;
    let pesan = badan["peringatan"][0]["pesan"].as_str().unwrap();
    assert!(pesan.contains("m.xlsx"), "{pesan}");
    // Periode laporan lain yang kosong.
    harus_masuk(
        &app,
        &cookie,
        "e2.xlsx",
        &self::ekspor(&[("SIM-1001", "Batal")]),
    )
    .await;
    let tanpa = satu_pesanan(&[("Total Penghasilan", 6.0), ("Harga Produk", 6.0)]);
    harus_masuk(&app, &cookie, "t2.xlsx", &tanpa).await;
    let badan = hapus_laporan(&app, &cookie, &berperiode).await;
    let pesan = badan["peringatan"][0]["pesan"].as_str().unwrap();
    assert!(
        pesan.contains("t2.xlsx") && !pesan.contains("e2.xlsx"),
        "{pesan}"
    );
}

#[sqlx::test]
async fn jumlah_pesanan_dan_dilewati_sama_di_dua_balasan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let masuk = [
        harus_masuk(&app, &cookie, "a.xlsx", &mingguan()).await,
        harus_masuk(&app, &cookie, "b.xlsx", &bulanan()).await,
        harus_masuk(&app, &cookie, "c.xlsx", &ekspor(&[("SIM-1001", "Batal")])).await,
    ];
    let (_, data) = kirim(&app, &cookie, "GET", "/api/data").await;
    for (i, (pesanan, dilewati)) in [(1, 0), (2, 4), (1, 0)].into_iter().enumerate() {
        for dari in [&masuk[i], &data["laporan"][i]] {
            assert_eq!(dari["pesanan"], pesanan, "{dari}");
            assert_eq!(dari["dilewati"], dilewati, "{dari}");
        }
    }
}

fn pesan_penuh(kode: u16, badan: &Value) -> &str {
    assert_eq!(
        (kode, &badan["kode"]),
        (413, &"berkas_terlalu_besar".into()),
        "{badan}"
    );
    badan["pesan"].as_str().unwrap()
}

#[sqlx::test]
async fn laporan_ke_21_ditolak(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let berkas = |i: usize| ekspor(&[(format!("UJI-{i:04}").leak(), "Selesai")]);
    for i in 0..20 {
        harus_masuk(&app, &cookie, "a.xlsx", &berkas(i)).await;
    }
    let (kode, badan) = unggah(&app, &cookie, "a.xlsx", &berkas(20)).await;
    let pesan = pesan_penuh(kode, &badan);
    assert!(pesan.contains("Hapus laporan"), "{pesan}");
    assert_eq!(jumlah_baris(&db).await[..2], [20, 20]);
}

#[sqlx::test]
async fn baris_per_berkas_dan_per_ruang_dibatasi(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let mut penyesuaian = vec![
        ["No.", "Tipe Penyesuaian", "Biaya Penyesuaian"]
            .map(T)
            .to_vec(),
    ];
    penyesuaian.extend((0..40_001).map(|_| vec![A(1.0), T("Uji"), A(1.0)]));
    let besar = buku(&[
        ("Income", vec![JUDUL.map(T).to_vec()]),
        ("Adjustment", penyesuaian),
    ]);
    let (kode, badan) = unggah(&app, &cookie, "besar.xlsx", &besar).await;
    let pesan = pesan_penuh(kode, &badan);
    assert!(pesan.contains("Unduh per minggu"), "{pesan}");

    harus_masuk(&app, &cookie, "a.xlsx", &mingguan()).await;
    sqlx::query(
        "INSERT INTO penyesuaian (ruang_id, laporan_id, tipe, jumlah, baris)
         SELECT ruang_id, id, 'isi', n, 1 FROM laporan, generate_series(1, 99987) n",
    )
    .execute(&db)
    .await
    .unwrap();
    // 2 komponen + 2 penyesuaian + 99.987 + 9 komponen = tepat 100.000.
    harus_masuk(&app, &cookie, "b.xlsx", &banyak(1)).await;
    let (kode, badan) = unggah(&app, &cookie, "c.xlsx", &banyak(2)).await;
    let pesan = pesan_penuh(kode, &badan);
    assert!(pesan.contains("Hapus laporan"), "{pesan}");
    assert_eq!(jumlah_baris(&db).await[0], 2);
}

#[sqlx::test]
async fn teks_galat_menyebut_perbaikan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (_, badan) = unggah(&app, &cookie, "a.xlsx", b"bukan xlsx").await;
    assert_eq!(
        badan["pesan"],
        "Berkas ini bukan .xlsx. Unduh laporan dari Seller Centre sebagai .xlsx, lalu unggah lagi."
    );
    harus_masuk(&app, &cookie, "a.xlsx", &mingguan()).await;
    let (kode, badan) = kirim(&app, &cookie, "POST", "/api/ruang/contoh").await;
    assert_eq!((kode, &badan["kode"]), (409, &"status_tidak_sah".into()));
    assert_eq!(
        badan["pesan"],
        "Ruang ini berisi datamu. Hapus data dulu untuk memakai toko contoh."
    );
}

#[sqlx::test]
async fn berkas_diurai_sebelum_kunci_ruang(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let mut tx = db.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM ruang FOR UPDATE")
        .execute(&mut *tx)
        .await
        .unwrap();
    let balasan = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        unggah(&app, &cookie, "a.xlsx", b"bukan xlsx"),
    )
    .await;
    assert_eq!(balasan.expect("menunggu kunci sebelum mengurai").0, 400);
}

#[sqlx::test]
async fn hapus_laporan_membersihkan_status_dan_pesanan_kosong(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let daftar =
        "SELECT coalesce(string_agg(concat_ws(' ', nomor, status), '; ' ORDER BY nomor), '')
                  FROM pesanan";
    let e1 = ekspor(&[
        ("SIM-1001", "Batal"),
        ("SIM-1005", "Batal"),
        ("SIM-2000", "Batal"),
    ]);
    let e1 = harus_masuk(&app, &cookie, "e1.xlsx", &e1).await;
    let e2 = harus_masuk(&app, &cookie, "e2.xlsx", &ekspor(&[("SIM-3000", "Batal")])).await;
    let m = harus_masuk(&app, &cookie, "m.xlsx", &mingguan()).await;
    // Kasus menahan pesanannya.
    sqlx::query(
        "INSERT INTO kasus (ruang_id, pesanan_id, jenis, status, butuh)
         SELECT ruang_id, id, 'pesanan_gagal', 'ditahan', 'keputusan'
         FROM pesanan WHERE nomor = 'SIM-1005'",
    )
    .execute(&db)
    .await
    .unwrap();
    // Masih ada ekspor lain: status tetap.
    hapus_laporan(&app, &cookie, &e1).await;
    assert_eq!(
        teks(&db, daftar).await,
        "SIM-1001 Batal; SIM-1005 Batal; SIM-2000 Batal; SIM-3000 Batal"
    );
    hapus_laporan(&app, &cookie, &e2).await;
    assert_eq!(teks(&db, daftar).await, "SIM-1001; SIM-1005");
    hapus_laporan(&app, &cookie, &m).await;
    // SIM-1001 punya kasus hasil sinkron sejak m.xlsx diunggah.
    assert_eq!(teks(&db, daftar).await, "SIM-1001; SIM-1005");
}

#[sqlx::test]
async fn unggahan_bersamaan_satu_yang_masuk(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let berkas = banyak(200);
    let (a, b) = tokio::join!(
        unggah(&app, &cookie, "a.xlsx", &berkas),
        unggah(&app, &cookie, "b.xlsx", &berkas)
    );
    let mut kode = [a.0, b.0];
    kode.sort();
    assert_eq!(kode, [200, 409], "{a:?} {b:?}");
    assert_eq!(jumlah_baris(&db).await[..3], [1, 200, 1800]);
}

#[sqlx::test]
async fn isi_ulang_contoh_dengan_kiriman(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let lain = ruang_baru(&app).await;
    harus_masuk(&app, &lain, "a.xlsx", &mingguan()).await;
    let ruang_lain = jumlah_baris(&db).await;
    let cookie = ruang_baru(&app).await;
    assert_eq!(
        kirim(&app, &cookie, "POST", "/api/ruang/contoh").await.0,
        200
    );
    let penuh = jumlah_baris(&db).await;
    sqlx::raw_sql(
        "UPDATE kasus k SET status = 'terkirim', nominal = 1000, jalur = 'klaim_ongkir', butuh = NULL
           FROM pesanan p WHERE p.id = k.pesanan_id AND p.nomor = 'SIM-1007';
         INSERT INTO surat (ruang_id, kasus_id, versi, jenis, narasi, isi, nominal, sidik, ditulis_oleh)
           SELECT ruang_id, id, 1, 'pertama', 'uji', 'uji', 1000, sha256('s'), 'templat' FROM kasus
           WHERE status = 'terkirim';
         INSERT INTO persetujuan (ruang_id, surat_id, sidik) SELECT ruang_id, id, sidik FROM surat;
         INSERT INTO kiriman (ruang_id, surat_id, persetujuan_id, cara, tanggal, batas_tanggapan)
           SELECT ruang_id, surat_id, id, 'sendiri', '2026-12-28', '2027-01-19' FROM persetujuan",
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(angka(&db, "SELECT count(*) FROM kiriman").await, 1);
    let (kode, badan) = kirim(&app, &cookie, "POST", "/api/ruang/contoh").await;
    assert_eq!(kode, 200, "{badan}");
    assert_eq!(angka(&db, "SELECT count(*) FROM kiriman").await, 0);
    assert_eq!(jumlah_baris(&db).await, penuh);
    let milik_lain = "SELECT count(*) FROM komponen k JOIN ruang r ON r.id = k.ruang_id
                      WHERE r.mode = 'sendiri'";
    assert_eq!(angka(&db, milik_lain).await, ruang_lain[2]);

    // Delapan pesan persis tabel TRD bagian 9.
    let harap: Vec<String> = include_str!("../docs/03-TRD.md")
        .lines()
        .filter_map(|b| {
            let sel: Vec<_> = b.split('|').map(str::trim).collect();
            (sel.len() == 5 && sel[2].starts_with("2026-12-"))
                .then(|| format!("{} {}", sel[2], sel[3]))
        })
        .collect();
    assert_eq!(harap.len(), 8);
    let mut pesan: Vec<String> = sqlx::query_scalar("SELECT tanggal || ' ' || teks FROM dokumen")
        .fetch_all(&db)
        .await
        .unwrap();
    let mut harap = harap;
    harap.sort();
    pesan.sort();
    assert_eq!(pesan, harap);
}

#[sqlx::test]
async fn karakter_kontrol_dibuang(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let berkas = buku(&[(
        "orders",
        vec![
            vec![T("No. Pesanan"), T("Status Pesanan")],
            vec![T("UJI-0001"), T("Ba\u{0}t\u{1}al")],
        ],
    )]);
    harus_masuk(&app, &cookie, "a.xlsx", &berkas).await;
    assert_eq!(teks(&db, "SELECT status FROM pesanan").await, "Batal");
}

#[sqlx::test]
async fn hapus_laporan_tidak_membenarkan_selisih(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    // Sheet selisih saja: pesanannya tidak pernah punya komponen.
    let hanya_selisih = |aktual: f64| {
        let judul = [
            "No. Pesanan",
            "Estimasi Ongkos Kirim",
            "Ongkos Kirim yang Dibayarkan",
        ];
        let income = vec![vec![T("No. Pesanan"), T("Total Penghasilan")]];
        let isi = vec![T("SIM-2001"), A(1000.0), A(aktual)];
        buku(&[
            ("Income", income),
            ("Shipping Fee Discrepancy", vec![judul.map(T).to_vec(), isi]),
        ])
    };
    harus_masuk(&app, &cookie, "a.xlsx", &hanya_selisih(3000.0)).await;
    harus_masuk(&app, &cookie, "b.xlsx", &hanya_selisih(4000.0)).await;
    assert_eq!(angka(&db, COCOK).await, 0);
    let tanpa = satu_pesanan(&[("Total Penghasilan", 5.0), ("Harga Produk", 5.0)]);
    let lain = harus_masuk(&app, &cookie, "c.xlsx", &tanpa).await;
    hapus_laporan(&app, &cookie, &lain).await;
    assert_eq!(angka(&db, "SELECT count(*) FROM selisih_ongkir").await, 1);
    assert_eq!(angka(&db, COCOK).await, 0);
}

fn pengajuan(nomor_pengajuan: &'static str) -> Vec<u8> {
    let judul = [
        "No. Pesanan",
        "No. Pengajuan",
        "Tanggal Dana Dilepaskan",
        "Total Penghasilan",
        "Ongkos Kirim Pengembalian Barang",
    ];
    let isi = vec![
        T("SIM-1001"),
        T(nomor_pengajuan),
        T("2026-12-10"),
        A(-100.0),
        A(-100.0),
    ];
    buku(&[("Income", vec![judul.map(T).to_vec(), isi])])
}

#[sqlx::test]
async fn pengajuan_hanya_di_satu_laporan_bertentangan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    for (lama, baru) in [("", "PG-1"), ("PG-1", "")] {
        let cookie = ruang_baru(&app).await;
        harus_masuk(&app, &cookie, "a.xlsx", &pengajuan(lama)).await;
        let sebelum = jumlah_baris(&db).await[2];
        let badan = harus_masuk(&app, &cookie, "b.xlsx", &pengajuan(baru)).await;
        peringatan(&badan, "angka_bertentangan");
        assert_eq!(badan["komponen"], 0, "{badan}");
        assert_eq!(jumlah_baris(&db).await[2], sebelum);
    }
    assert_eq!(angka(&db, COCOK).await, 0);
    // Dua pengajuan yang berbeda memang dua potongan.
    let cookie = ruang_baru(&app).await;
    let satu = harus_masuk(&app, &cookie, "a.xlsx", &pengajuan("PG-1")).await;
    let dua = harus_masuk(&app, &cookie, "b.xlsx", &pengajuan("PG-2")).await;
    assert_eq!(dua["komponen"], satu["komponen"], "{dua}");
}
