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
