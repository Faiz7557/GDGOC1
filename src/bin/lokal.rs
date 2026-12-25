use penagih_hak::{aplikasi, keadaan_dari_env};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let k = keadaan_dari_env()
        .await
        .map_err(|_| "konfigurasi belum lengkap")?;
    let pendengar = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("http://127.0.0.1:3000");
    axum::serve(pendengar, aplikasi(k)).await?;
    Ok(())
}
