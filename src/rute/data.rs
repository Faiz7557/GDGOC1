use crate::{
    Keadaan, db,
    galat::Galat,
    kasus,
    rute::ruang::{Mode, Ruang},
    simulasi,
};
use axum::{
    Json,
    extract::{Multipart, Path, State, multipart::MultipartError, multipart::MultipartRejection},
    http::StatusCode,
};
use serde_json::{Value, json};
use uuid::Uuid;

/// 4 MB untuk berkasnya, ditambah ruang untuk pembungkus multipart.
pub const MAKS_BADAN: usize = 4 * 1024 * 1024 + 64 * 1024;

pub(super) fn galat_unggah(e: MultipartError) -> Galat {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        Galat::BerkasTerlaluBesar
    } else {
        Galat::MasukanSalah
    }
}

pub async fn unggah(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Result<Multipart, MultipartRejection>,
) -> Result<Json<Value>, Galat> {
    let mut badan = badan.map_err(|_| Galat::MasukanSalah)?;
    let bagian = badan.next_field().await.map_err(galat_unggah)?;
    let bagian = bagian.ok_or(Galat::MasukanSalah)?;
    let nama = bagian.file_name().ok_or(Galat::MasukanSalah)?.to_string();
    let isi = bagian.bytes().await.map_err(galat_unggah)?;

    let berkas = db::laporan::baca(&isi).await?;

    let mut tx = k.db.begin().await?;
    let hari_ini = db::laporan::kunci(&mut tx, ruang.id).await?.1;
    let ruang = Ruang { hari_ini, ..ruang };
    let r = db::laporan::simpan(&mut tx, ruang.id, &nama, berkas).await?;
    db::kasus::baca_ulang_tanpa_nomor(&mut tx, ruang.id).await?;
    sqlx::query("UPDATE ruang SET mode = 'sendiri' WHERE id = $1 AND mode = 'kosong'")
        .bind(ruang.id)
        .execute(&mut *tx)
        .await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(json!({
        "id": r.id.to_string(),
        "jenis": r.jenis,
        "dari": r.dari.map(|d| d.to_string()),
        "sampai": r.sampai.map(|d| d.to_string()),
        "pesanan": r.pesanan,
        "komponen": r.komponen,
        "penyesuaian": r.penyesuaian,
        "selisih": r.selisih,
        "dilewati": r.dilewati,
        "peringatan": r.peringatan.iter().map(Value::from).collect::<Vec<_>>(),
    })))
}

pub async fn hapus(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
) -> Result<Json<Value>, Galat> {
    let id = Uuid::parse_str(&id).map_err(|_| Galat::TidakAda)?;
    let mut tx = k.db.begin().await?;
    let hari_ini = db::laporan::kunci(&mut tx, ruang.id).await?.1;
    let ruang = Ruang { hari_ini, ..ruang };
    let tumpang = db::laporan::hapus(&mut tx, ruang.id, id).await?;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    let peringatan: Vec<Value> = (!tumpang.is_empty())
        .then(|| {
            let pesan = format!(
                "Periodenya mungkin tumpang tindih dengan {}. Baris yang sama ikut terhapus; \
                 hapus lalu unggah ulang laporan itu.",
                tumpang.join(", ")
            );
            json!({ "kode": "periode_tumpang_tindih", "pesan": pesan })
        })
        .into_iter()
        .collect();
    Ok(Json(json!({ "dihapus": true, "peringatan": peringatan })))
}

pub async fn lihat(State(k): State<Keadaan>, ruang: Ruang) -> Result<Json<Value>, Galat> {
    let mut db = k.db.acquire().await?;
    Ok(Json(db::laporan::daftar(&mut db, ruang.id).await?))
}

pub async fn contoh(State(k): State<Keadaan>, ruang: Ruang) -> Result<Json<Value>, Galat> {
    let mut tx = k.db.begin().await?;
    // Diperiksa di bawah kunci: unggahan yang berjalan bersamaan tidak boleh ikut terhapus (R15).
    if db::laporan::kunci(&mut tx, ruang.id).await?.0 == "sendiri" {
        return Err(Galat::RuangBerisiData);
    }
    simulasi::isi_toko_contoh(&mut tx, ruang.id).await?;
    // Tanggal simulasi baru saja dipasang, jadi ruang dari ekstraktor sudah basi.
    let ruang = Ruang {
        mode: Mode::Contoh,
        hari_ini: simulasi::HARI_INI,
        ..ruang
    };
    // Mode AI: kasus lama baru saja dihapus, jadi ini tidak melakukan apa-apa (R4).
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    tx.commit().await?;
    Ok(Json(
        json!({ "mode": "contoh", "hari_ini": ruang.hari_ini.to_string() }),
    ))
}
