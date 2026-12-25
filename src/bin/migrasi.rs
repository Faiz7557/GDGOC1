use sqlx::{Connection, PgConnection};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL belum diisi")?;
    let mut db = PgConnection::connect(&url).await?;
    sqlx::migrate!().run(&mut db).await?;
    println!("migrasi selesai");
    Ok(())
}
