use crate::{
    Keadaan,
    agen::{
        bersih_teks,
        putaran::{self, JenisJalan, Peristiwa},
    },
    db,
    galat::Galat,
    rute::ruang::Ruang,
    samar::samar,
};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::convert::Infallible;
use uuid::Uuid;

const PERINTAH: &str = "Periksa laporan ini. Tagih potongan yang salah, dan jangan tagih yang sah.";
const MAKS_PERINTAH: usize = 500;

fn uuid(teks: &str) -> Result<Uuid, Galat> {
    Uuid::parse_str(teks).map_err(|_| Galat::TidakAda)
}

fn perintah(badan: &[u8]) -> Result<String, Galat> {
    if badan.is_empty() {
        return Ok(PERINTAH.into());
    }
    let v: Value = serde_json::from_slice(badan).map_err(|_| Galat::MasukanSalah)?;
    let teks = match &v["perintah"] {
        Value::Null if v.is_object() => String::new(),
        // Perintah ikut dikirim ke AI.
        Value::String(t) => samar(&bersih_teks(t)),
        _ => return Err(Galat::MasukanSalah),
    };
    if teks.chars().count() > MAKS_PERINTAH {
        return Err(Galat::MasukanSalah);
    }
    Ok(if teks.is_empty() {
        PERINTAH.into()
    } else {
        teks
    })
}

pub async fn mulai(
    State(k): State<Keadaan>,
    ruang: Ruang,
    badan: Bytes,
) -> Result<Json<Value>, Galat> {
    let perintah = perintah(&badan)?;
    let id = putaran::mulai(&k.db, &ruang, JenisJalan::Periksa, &perintah).await?;
    Ok(Json(json!({ "id": id.to_string() })))
}

fn peristiwa(p: Peristiwa) -> Result<Event, Infallible> {
    let (nama, data) = match p {
        Peristiwa::Langkah(l) => ("langkah", l),
        Peristiwa::Lanjut => ("lanjut", json!({})),
        Peristiwa::Tunggu(detik) => ("lanjut", json!({ "tunggu": detik })),
        Peristiwa::Selesai => ("selesai", json!({})),
        Peristiwa::Galat(Galat::AgenSedangJalan) => (
            "galat",
            json!({ "kode": "agen_sedang_jalan", "pesan": "AI masih bekerja. Tunggu sebentar." }),
        ),
        Peristiwa::Galat(Galat::JalanDiganti) => (
            "galat",
            json!({ "kode": "jalan_diganti", "pesan": "Pemeriksaan ini diganti yang lebih baru." }),
        ),
        Peristiwa::Galat(e) => {
            eprintln!("jalan: {e:?}");
            (
                "galat",
                json!({ "kode": "gangguan", "pesan": "Ada gangguan. Coba lagi." }),
            )
        }
    };
    Ok(Event::default().event(nama).data(data.to_string()))
}

pub async fn lanjut(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
) -> Result<Response, Galat> {
    let aliran = putaran::lanjut(&k, &ruang, uuid(&id)?).await?;
    Ok((
        // Tanpa ini proksi boleh menahan aliran sampai selesai.
        [("x-accel-buffering", "no")],
        Sse::new(aliran.map(peristiwa)).keep_alive(KeepAlive::default()),
    )
        .into_response())
}

pub async fn lihat(
    State(k): State<Keadaan>,
    ruang: Ruang,
    Path(id): Path<String>,
) -> Result<Json<Value>, Galat> {
    let mut db = k.db.acquire().await?;
    Ok(Json(db::jalan::lihat(&mut db, ruang.id, uuid(&id)?).await?))
}
