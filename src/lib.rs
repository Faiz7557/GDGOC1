pub mod agen;
pub mod aturan;
pub mod dasar;
pub mod db;
pub mod galat;
pub mod kalender;
pub mod kasus;
pub mod laporan;
pub mod rute;
pub mod samar;
pub mod simulasi;
pub mod surat;
pub mod uang;

use agen::gemini::{self, Gemini};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, Method, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use galat::Galat;
use rute::{
    data, jalan, kasus as rute_kasus,
    ruang::{self, BatasRuang},
    simulasi as rute_simulasi,
};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use std::{sync::Arc, time::Duration};

#[derive(Clone)]
pub struct Keadaan {
    pub db: sqlx::PgPool,
    pub cron_secret: String,
    pub di_vercel: bool,
    pub batas_ruang: BatasRuang,
    pub otak: Arc<agen::Otak>,
}

pub fn aplikasi(k: Keadaan) -> Router {
    Router::new()
        .route("/api/sehat", get(sehat))
        .route("/api/ruang", get(ruang::lihat).delete(ruang::hapus))
        .route("/api/ruang/contoh", post(data::contoh))
        .route(
            "/api/laporan",
            post(data::unggah).layer(DefaultBodyLimit::max(data::MAKS_BADAN)),
        )
        .route("/api/laporan/{id}", delete(data::hapus))
        .route("/api/data", get(data::lihat))
        .route("/api/pesan", post(data::pesan))
        .route(
            "/api/pesan/gambar",
            post(data::gambar).layer(DefaultBodyLimit::max(rute_kasus::MAKS_BADAN_FOTO)),
        )
        .route("/api/pesan/{id}/benarkan", post(data::benarkan))
        .route("/api/keputusan/{id}/koreksi", post(data::koreksi))
        .route("/api/kasus/{id}", get(rute_kasus::lihat))
        .route("/api/kasus/{id}/jawab", post(rute_kasus::jawab))
        .route(
            "/api/kasus/{id}/foto",
            post(rute_kasus::foto).layer(DefaultBodyLimit::max(rute_kasus::MAKS_BADAN_FOTO)),
        )
        .route("/api/kasus/{id}/tutup", post(rute_kasus::tutup))
        .route("/api/kasus/{id}/buka", post(rute_kasus::buka))
        .route("/api/kasus/{id}/ajukan-lagi", post(rute_kasus::ajukan_lagi))
        .route("/api/kasus/{id}/surat", post(rute_kasus::surat))
        .route("/api/kasus/{id}/setujui", post(rute_kasus::setujui))
        .route(
            "/api/kasus/{id}/batal-setuju",
            post(rute_kasus::batal_setuju),
        )
        .route(
            "/api/kasus/{id}/kirim-sendiri",
            post(rute_kasus::kirim_sendiri),
        )
        .route(
            "/api/kasus/{id}/berkas-sengketa",
            get(rute_kasus::berkas_sengketa),
        )
        .route("/api/berkas/{id}", get(rute_kasus::berkas))
        .route("/api/simulasi/maju", post(rute_simulasi::maju))
        .route("/api/simulasi/balas", post(rute_simulasi::balas))
        .route("/api/simulasi/cairkan", post(rute_simulasi::cairkan))
        .route("/api/jalan", post(jalan::mulai))
        .route("/api/jalan/{id}", get(jalan::lihat))
        .route("/api/jalan/{id}/lanjut", post(jalan::lanjut))
        .route("/api/tugas/bersih", get(ruang::bersih))
        .fallback(async || Galat::TidakAda)
        .method_not_allowed_fallback(async || Galat::MetodeSalah)
        // Di dalam `periksa_asal`: permintaan lintas asal tidak memakan jatah unggah.
        .layer(middleware::from_fn_with_state(
            k.clone(),
            ruang::batas_unggah,
        ))
        .layer(middleware::from_fn(periksa_asal))
        // Paling luar, supaya balasan galat juga membawa header ini.
        .layer(middleware::from_fn(header_keamanan))
        .with_state(k)
}

pub async fn keadaan_dari_env() -> Result<Keadaan, Galat> {
    let url = std::env::var("DATABASE_URL").map_err(|_| {
        eprintln!("DATABASE_URL belum diisi");
        Galat::Gangguan
    })?;
    // Cache prepared statement sqlx sengaja dibiarkan aktif: PgBouncer mode transaksi (Neon)
    // melacak statement bernama, sedangkan statement tanpa nama bisa hilang di antara dua Sync.
    let db = PgPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(Duration::from_secs(8))
        .connect_lazy(&url)?;
    Ok(Keadaan {
        db,
        cron_secret: std::env::var("CRON_SECRET").unwrap_or_default(),
        di_vercel: std::env::var_os("VERCEL").is_some(),
        batas_ruang: BatasRuang::default(),
        otak: Arc::new(otak_dari_env()),
    })
}

fn otak_dari_env() -> agen::Otak {
    if let Some(otak) = agen::dari_rekaman(std::env::var("AI_REKAMAN").ok().as_deref()) {
        // Supaya balasan tetap tidak disangka AI sungguhan.
        eprintln!("ai: AI_REKAMAN=1, memakai balasan rekaman, bukan Gemini");
        return otak;
    }
    let kunci = std::env::var("GEMINI_API_KEY").unwrap_or_default();
    let kunci = kunci.trim();
    if std::env::var("AI_AKTIF").is_ok_and(|v| v == "0") || kunci.is_empty() {
        return agen::Otak::Mati;
    }
    let model = std::env::var("MODEL_AI")
        .ok()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| gemini::MODEL.into());
    Gemini::baru(gemini::URL, kunci, &model, gemini::BATAS_WAKTU)
        .map_or(agen::Otak::Mati, agen::Otak::Gemini)
}

async fn sehat(State(k): State<Keadaan>) -> Result<Json<Value>, Galat> {
    sqlx::query("SELECT 1").execute(&k.db).await?;
    Ok(Json(json!({ "database": true })))
}

async fn periksa_asal(permintaan: Request, lanjut: Next) -> Response {
    if !matches!(*permintaan.method(), Method::GET | Method::HEAD) {
        let header = permintaan.headers();
        let asal = header
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split_once("://"))
            .map(|(_, host)| host.as_bytes());
        if asal.is_none() || asal != header.get(header::HOST).map(HeaderValue::as_bytes) {
            return Galat::AsalDitolak.into_response();
        }
    }
    lanjut.run(permintaan).await
}

async fn header_keamanan(permintaan: Request, lanjut: Next) -> Response {
    let api = permintaan.uri().path().starts_with("/api");
    let mut balasan = lanjut.run(permintaan).await;
    // 410 boleh disimpan peramban menurut HTTP, padahal ruang baru memakai alamat yang sama.
    if api {
        balasan
            .headers_mut()
            .entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static("no-store"));
    }
    for (nama, nilai) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; img-src 'self' data: blob:; frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        balasan
            .headers_mut()
            .insert(nama, HeaderValue::from_static(nilai));
    }
    balasan
}
