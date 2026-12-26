//! Batas pemakaian per alamat IP dan per hari kuota (R62).
mod bersama;

use axum::Router;
use bersama::{keadaan, minta_lengkap, otak_rekaman};
use penagih_hak::{
    agen::{GalatOtak, Masukan, Tujuan, anggaran::panggil_berbayar},
    aplikasi,
};
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

const HOST: (&str, &str) = ("host", "app.test");
const ASAL: (&str, &str) = ("origin", "https://app.test");

/// Ruang baru dari alamat `ip`; balasan berupa cookie dan id-nya.
async fn ruang(app: &Router, db: &PgPool, ip: &str) -> (String, Uuid) {
    let header = [("x-vercel-forwarded-for", ip)];
    let (kode, header, _) = minta_lengkap(app.clone(), "GET", "/api/ruang", &header, "").await;
    assert_eq!(kode, 200);
    let cookie = header["set-cookie"].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_string();
    let id = sqlx::query_scalar("SELECT id FROM ruang ORDER BY dibuat DESC LIMIT 1")
        .fetch_one(db)
        .await
        .unwrap();
    (cookie, id)
}

async fn hapus(app: &Router, cookie: &str) {
    let header = [HOST, ASAL, ("cookie", cookie)];
    let (kode, _, _) = minta_lengkap(app.clone(), "DELETE", "/api/ruang", &header, "").await;
    assert_eq!(kode, 200);
}

/// `false` bila jatahnya habis.
async fn boleh(db: &PgPool, ruang: Uuid) -> bool {
    let m = Masukan {
        tujuan: Tujuan::Baca,
        instruksi: "uji",
        item: vec![json!({ "role": "user", "parts": [{ "text": "halo" }] })],
        alat: &[],
        skema: None,
    };
    let hasil = panggil_berbayar(db, ruang, &otak_rekaman(), m).await;
    !matches!(hasil, Err(GalatOtak::AnggaranHabis))
}

async fn sql(db: &PgPool, teks: &'static str) {
    sqlx::query(AssertSqlSafe(teks)).execute(db).await.unwrap();
}

#[sqlx::test]
async fn jatah_ai_per_ip_bertahan_walau_ruang_dihapus(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    for _ in 0..3 {
        let (cookie, id) = ruang(&app, &db, "203.0.113.1").await;
        for n in 0..50 {
            assert!(boleh(&db, id).await, "panggilan {n}");
        }
        hapus(&app, &cookie).await;
    }
    let (_, baru) = ruang(&app, &db, "203.0.113.1").await;
    assert!(!boleh(&db, baru).await, "panggilan ke-151");
    let (_, lain) = ruang(&app, &db, "203.0.113.2").await;
    assert!(boleh(&db, lain).await);
    sql(
        &db,
        "UPDATE pemakaian_ai SET dibuat = now() - interval '25 hours'",
    )
    .await;
    assert!(boleh(&db, baru).await);
    // Alamat mentah tidak disimpan.
    let mentah: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pemakaian_ai p WHERE p::text LIKE '%203.0.113%'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(mentah, 0);
}

#[sqlx::test]
async fn anggaran_global_per_hari_gemini(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let (_, id) = ruang(&app, &db, "203.0.113.1").await;
    sql(&db, "UPDATE anggaran_ai SET terpakai = batas").await;
    assert!(!boleh(&db, id).await, "habis hari ini");
    sql(&db, "UPDATE anggaran_ai SET hari = hari - 1").await;
    assert!(boleh(&db, id).await, "hari kuota berganti");
    let terpakai: i64 = sqlx::query_scalar("SELECT terpakai FROM anggaran_ai")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(terpakai, 0);
    // Jam yang mundur tidak membuka anggaran baru.
    sql(
        &db,
        "UPDATE anggaran_ai SET terpakai = batas, hari = hari + 1",
    )
    .await;
    assert!(!boleh(&db, id).await, "jam mundur");
}

async fn unggah(app: &Router, cookie: &str, ip: &str, byte: usize) -> (u16, Value) {
    let badan = format!(
        "--X\r\ncontent-disposition: form-data; name=\"berkas\"; filename=\"a.xlsx\"\r\n\r\n{}\r\n--X--\r\n",
        "x".repeat(byte)
    );
    let header = [
        HOST,
        ASAL,
        ("cookie", cookie),
        ("x-vercel-forwarded-for", ip),
        ("content-type", "multipart/form-data; boundary=X"),
    ];
    let (kode, _, isi) = minta_lengkap(app.clone(), "POST", "/api/laporan", &header, &badan).await;
    (kode, isi)
}

#[sqlx::test]
async fn unggahan_30_mb_per_ip(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let empat = 4 * 1024 * 1024 - 1024;
    let (cookie, _) = ruang(&app, &db, "203.0.113.1").await;
    for n in 0..7 {
        let (kode, isi) = unggah(&app, &cookie, "203.0.113.1", empat).await;
        assert_eq!(isi["kode"], "berkas_bukan_xlsx", "unggahan {n}: {kode}");
    }
    hapus(&app, &cookie).await;
    let (cookie, _) = ruang(&app, &db, "203.0.113.1").await;
    let (kode, isi) = unggah(&app, &cookie, "203.0.113.1", empat).await;
    assert_eq!(kode, 413, "{isi}");
    assert!(isi["pesan"].as_str().unwrap().contains("30 MB"), "{isi}");
    let (lain, _) = ruang(&app, &db, "203.0.113.2").await;
    let (_, isi) = unggah(&app, &lain, "203.0.113.2", empat).await;
    assert_eq!(isi["kode"], "berkas_bukan_xlsx");
    sql(
        &db,
        "UPDATE unggahan SET dibuat = now() - interval '25 hours'",
    )
    .await;
    let (_, isi) = unggah(&app, &cookie, "203.0.113.1", empat).await;
    assert_eq!(isi["kode"], "berkas_bukan_xlsx");
}

#[sqlx::test]
async fn tanpa_cookie_ditandai_sesi_hilang(db: PgPool) {
    let app = aplikasi(keadaan(db));
    let (kode, _, isi) = minta_lengkap(app, "POST", "/api/pesan", &[HOST, ASAL], "{}").await;
    assert_eq!((kode, isi["kode"].as_str()), (404, Some("tidak_ada")));
    assert_eq!(isi["sesi_hilang"], true);
    assert!(isi["pesan"].as_str().unwrap().contains("ookie"), "{isi}");
}

#[sqlx::test]
async fn sidik_alamat_digarami(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let (_, id) = ruang(&app, &db, "203.0.113.9").await;
    // Sidik tanpa garam bisa ditebak balik dengan mencoba semua IPv4.
    let polos: bool = sqlx::query_scalar(
        "SELECT sidik_alamat = sha256(convert_to('203.0.113.9', 'UTF8')) FROM ruang WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!polos);
}
