use penagih_hak::{aplikasi, keadaan_dari_env};
use tower::ServiceBuilder;
use vercel_runtime::{Error, axum::VercelLayer};

#[tokio::main]
async fn main() -> Result<(), Error> {
    let k = keadaan_dari_env()
        .await
        .map_err(|_| "konfigurasi belum lengkap")?;
    let layanan = ServiceBuilder::new()
        .layer(VercelLayer::new())
        .service(aplikasi(k));
    vercel_runtime::run(layanan).await
}
