// Tiap berkas uji adalah biner sendiri dan tidak selalu memakai semua pembantu.
#![allow(dead_code)]

use axum::{Router, body::Body, http::HeaderMap, http::Request};
use penagih_hak::{
    Keadaan,
    agen::{Otak, Rekaman},
};
use serde_json::Value;
use sqlx::PgPool;
use std::sync::Arc;
use tower::ServiceExt;

pub const RAHASIA: &str = "rahasia-uji";

pub fn keadaan(db: PgPool) -> Keadaan {
    Keadaan {
        db,
        cron_secret: RAHASIA.into(),
        di_vercel: true,
        batas_ruang: Default::default(),
        otak: Default::default(),
    }
}

/// AI menyala tanpa jaringan.
pub fn otak_rekaman() -> Arc<Otak> {
    Arc::new(Otak::Rekaman(Rekaman::default()))
}

pub async fn minta(app: Router, metode: &str, rute: &str) -> (u16, Value) {
    let (kode, _, badan) = minta_lengkap(app, metode, rute, &[], "").await;
    (kode, badan)
}

pub async fn minta_lengkap(
    app: Router,
    metode: &str,
    rute: &str,
    header: &[(&str, &str)],
    badan: &str,
) -> (u16, HeaderMap, Value) {
    let mut permintaan = Request::builder().method(metode).uri(rute);
    for (nama, nilai) in header {
        permintaan = permintaan.header(*nama, *nilai);
    }
    let permintaan = permintaan.body(Body::from(badan.to_string())).unwrap();
    let balasan = app.oneshot(permintaan).await.unwrap();
    let kode = balasan.status().as_u16();
    let header = balasan.headers().clone();
    let badan = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        kode,
        header,
        serde_json::from_slice(&badan).unwrap_or(Value::Null),
    )
}
