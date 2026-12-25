mod bersama;

use bersama::{keadaan, minta, minta_lengkap};
use penagih_hak::aplikasi;
use sqlx::PgPool;

#[sqlx::test(migrations = false)]
async fn sehat_membaca_database(db: PgPool) {
    let (kode, badan) = minta(aplikasi(keadaan(db)), "GET", "/api/sehat").await;
    assert_eq!(kode, 200);
    assert_eq!(badan["database"], true);
}

#[sqlx::test(migrations = false)]
async fn rute_tak_dikenal_json(db: PgPool) {
    let (kode, badan) = minta(aplikasi(keadaan(db)), "GET", "/api/tidak-ada").await;
    assert_eq!((kode, badan["kode"].as_str()), (404, Some("tidak_ada")));
}

#[sqlx::test(migrations = false)]
async fn database_mati_dijawab_gangguan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    db.close().await;
    let (kode, badan) = minta(app, "GET", "/api/sehat").await;
    assert_eq!((kode, badan["kode"].as_str()), (500, Some("gangguan")));
}

#[sqlx::test(migrations = false)]
async fn metode_salah_json(db: PgPool) {
    let app = aplikasi(keadaan(db));
    let asal = [("host", "app.test"), ("origin", "https://app.test")];
    let (kode, _, badan) = minta_lengkap(app, "POST", "/api/sehat", &asal, "").await;
    assert_eq!((kode, badan["kode"].as_str()), (405, Some("tidak_ada")));
    assert!(badan["pesan"].is_string());
}
