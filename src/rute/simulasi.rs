//! Panel simulasi: hanya di toko contoh. Tidak ada yang keluar dari aplikasi.

use crate::{
    Keadaan,
    agen::{Otak, baca::baca_semua},
    db,
    galat::Galat,
    kalender::tambah_hari_kerja,
    kasus,
    rute::ruang::{Mode, Ruang},
    simulasi, surat,
};
use axum::{Json, body::Bytes, extract::State};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

/// Kunci ruang, lalu pastikan isinya masih toko contoh.
async fn buka(k: &Keadaan, ruang: Ruang) -> Result<(Transaction<'static, Postgres>, Ruang), Galat> {
    let mut tx = k.db.begin().await?;
    let (mode, hari_ini) = db::laporan::kunci(&mut tx, ruang.id).await?;
    if mode != Mode::Contoh.nama() {
        return Err(Galat::StatusTidakSah);
    }
    let ruang = Ruang {
        mode: Mode::Contoh,
        hari_ini,
        ..ruang
    };
    Ok((tx, ruang))
}

fn badan_json(badan: &[u8]) -> Result<Value, Galat> {
    serde_json::from_slice(badan).map_err(|_| Galat::MasukanSalah)
}

fn kasus_diminta(v: &Value) -> Result<Uuid, Galat> {
    let id = v["kasus_id"].as_str().ok_or(Galat::MasukanSalah)?;
    Uuid::parse_str(id).map_err(|_| Galat::TidakAda)
}

pub async fn maju(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    let hari = badan_json(&badan)?["hari_kerja"]
        .as_u64()
        .filter(|h| (1..=20).contains(h))
        .ok_or(Galat::MasukanSalah)?;
    let (mut tx, ruang) = buka(&k, ruang).await?;
    let hari_ini = tambah_hari_kerja(ruang.hari_ini, hari as u32);
    sqlx::query("UPDATE ruang SET hari_simulasi = $2 WHERE id = $1")
        .bind(ruang.id)
        .bind(hari_ini)
        .execute(&mut *tx)
        .await?;
    let ruang = Ruang { hari_ini, ..ruang };
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(json!({ "hari_ini": hari_ini.to_string() })))
}

/// Balasan masuk sebagai pesan biasa; statusnya baru berubah sesudah Pembaca mengartikannya.
pub async fn balas(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    let v = badan_json(&badan)?;
    let id = kasus_diminta(&v)?;
    let (mut tx, ruang) = buka(&k, ruang).await?;
    let status = db::kasus::satu(&mut tx, ruang.id, id).await?.isi.status;
    let jenis = v["jenis"].as_str().unwrap_or("");
    let nomor = db::surat::sebutan(&mut tx, ruang.id, &[id]).await?.concat();
    let teks = simulasi::pesan_balasan(jenis, &nomor).ok_or(Galat::MasukanSalah)?;
    // PPh 22 tidak bernomor pesanan, jadi balasan tidak bisa dicocokkan kepadanya.
    let menunggu = status == "terkirim" || (status == "tanpa_jawaban" && jenis != "minta_bukti");
    if !menunggu || nomor == "PPh 22" {
        return Err(Galat::StatusTidakSah);
    }
    db::pesan::tambah(
        &mut tx,
        ruang.id,
        "platform_tiruan",
        &teks,
        ruang.hari_ini,
        true,
    )
    .await?;
    tx.commit().await?;

    // Tanpa kunci selama AI dipanggil (R33). Kuota penuh: pola kata saja, penjual yang ditanya.
    if let Err(e) = baca_semua(&k.db, &ruang, &k.otak, None).await {
        if !matches!(e, Galat::AiPenuh(_)) {
            return Err(e);
        }
        baca_semua(&k.db, &ruang, &Otak::Mati, None).await?;
    }
    let (mut tx, ruang) = buka(&k, ruang).await?;
    kasus::sinkron(&mut tx, &ruang).await?;
    let status = db::kasus::satu(&mut tx, ruang.id, id).await?.isi.status;
    tx.commit().await?;
    Ok(Json(json!({ "status": status })))
}

pub async fn cairkan(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    let id = kasus_diminta(&badan_json(&badan)?)?;
    let (mut tx, ruang) = buka(&k, ruang).await?;
    let c = db::kasus::satu(&mut tx, ruang.id, id).await?;
    let sah = ["terkirim", "tanpa_jawaban", "dijanjikan", "menunggu"];
    if !sah.contains(&c.isi.status.as_str()) {
        return Err(Galat::StatusTidakSah);
    }
    let nominal = surat::sisa(&mut tx, &ruang, &c)
        .await?
        .ok_or(Galat::SisaTidakDiketahui)?;
    if nominal.0 <= 0 {
        return Err(Galat::StatusTidakSah);
    }
    let nomor = db::surat::sebutan(&mut tx, ruang.id, &[id]).await?.concat();
    let pesanan = c.pesanan_id.map(|_| nomor.as_str());
    let isi = simulasi::laporan_pencairan(&c.jenis, pesanan, nominal, ruang.hari_ini)?;
    let nama = format!("pencairan-simulasi-{}.xlsx", pesanan.unwrap_or("pph"));
    let berkas = db::laporan::baca(&isi).await?;
    db::laporan::simpan(&mut tx, ruang.id, &nama, berkas).await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    let status = db::kasus::satu(&mut tx, ruang.id, id).await?.isi.status;
    tx.commit().await?;
    Ok(Json(json!({ "status": status })))
}
