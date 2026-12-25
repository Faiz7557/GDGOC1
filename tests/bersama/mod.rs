use axum::{Router, body::Body, http::Request};
use penagih_hak::Keadaan;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

pub fn keadaan(db: PgPool) -> Keadaan {
    Keadaan { db }
}

pub async fn minta(app: Router, metode: &str, rute: &str) -> (u16, Value) {
    let permintaan = Request::builder()
        .method(metode)
        .uri(rute)
        .body(Body::empty())
        .unwrap();
    let balasan = app.oneshot(permintaan).await.unwrap();
    let kode = balasan.status().as_u16();
    let badan = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    (kode, serde_json::from_slice(&badan).unwrap_or(Value::Null))
}
