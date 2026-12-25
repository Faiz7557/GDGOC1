mod bersama;

use bersama::{keadaan, minta};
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
