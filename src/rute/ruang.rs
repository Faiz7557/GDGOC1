use crate::{Keadaan, agen::anggaran, db, galat::Galat, kalender::hari_ini_wib, kasus};
use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{HeaderMap, header, request::Parts},
    response::{AppendHeaders, IntoResponse, Response},
};
use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

// Lebih panjang dari umur ruang: peramban harus masih membawa cookie supaya bisa
// diberi tahu bahwa datanya sudah dihapus.
const UMUR_COOKIE: u32 = 7 * 24 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Kosong,
    Contoh,
    Sendiri,
}

impl Mode {
    fn dari(nama: &str) -> Mode {
        match nama {
            "contoh" => Mode::Contoh,
            "sendiri" => Mode::Sendiri,
            _ => Mode::Kosong,
        }
    }

    pub fn nama(self) -> &'static str {
        match self {
            Mode::Kosong => "kosong",
            Mode::Contoh => "contoh",
            Mode::Sendiri => "sendiri",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Ruang {
    pub id: Uuid,
    pub mode: Mode,
    pub hari_ini: NaiveDate,
}

impl From<&db::ruang::Baris> for Ruang {
    fn from(b: &db::ruang::Baris) -> Self {
        Ruang {
            id: b.id,
            mode: Mode::dari(&b.mode),
            hari_ini: b.hari_simulasi.unwrap_or_else(|| hari_ini_wib(Utc::now())),
        }
    }
}

enum Cari {
    TanpaCookie,
    // Tidak dikenal (sudah disapu) atau lewat umur: bagi penjual sama saja.
    Dihapus,
    Ada(db::ruang::Baris),
}

async fn cari(k: &Keadaan, header: &HeaderMap) -> Result<Cari, Galat> {
    let token = header
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|c| c.trim().strip_prefix("ruang="));
    let Some(token) = token else {
        return Ok(Cari::TanpaCookie);
    };
    Ok(
        match db::ruang::cari(&k.db, &Sha256::digest(token)).await? {
            Some(b) if b.hidup => Cari::Ada(b),
            _ => Cari::Dihapus,
        },
    )
}

fn cookie(token: &str, umur: u32) -> AppendHeaders<[(header::HeaderName, String); 1]> {
    AppendHeaders([(
        header::SET_COOKIE,
        format!("ruang={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={umur}"),
    )])
}

fn dihapus() -> Response {
    (cookie("", 0), Galat::RuangDihapus).into_response()
}

impl FromRequestParts<Keadaan> for Ruang {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, k: &Keadaan) -> Result<Self, Response> {
        match cari(k, &parts.headers)
            .await
            .map_err(Galat::into_response)?
        {
            Cari::Ada(b) => Ok(Ruang::from(&b)),
            Cari::Dihapus => Err(dihapus()),
            Cari::TanpaCookie => Err(Galat::TidakAda.into_response()),
        }
    }
}

const BATAS_PER_JAM: usize = 30;
const BATAS_ALAMAT: usize = 10_000;
const SEJAM: Duration = Duration::from_secs(3600);

// ponytail: di memori satu proses, jadi longgar bila ada beberapa proses; anggaran di
// database tetap menahan biaya.
#[derive(Clone, Default)]
pub struct BatasRuang(Arc<Mutex<HashMap<String, Vec<Instant>>>>);

impl BatasRuang {
    fn catat(&self, alamat: &str) -> Result<(), Galat> {
        let mut peta = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let kini = Instant::now();
        peta.retain(|_, waktu| {
            waktu.retain(|w| kini.duration_since(*w) < SEJAM);
            !waktu.is_empty()
        });
        // Dikosongkan saat penuh: lebih baik batas sempat longgar daripada memori terus naik
        // atau pengunjung baru ikut terkunci.
        if peta.len() >= BATAS_ALAMAT && !peta.contains_key(alamat) {
            peta.clear();
        }
        let waktu = peta.entry(alamat.to_string()).or_default();
        if waktu.len() >= BATAS_PER_JAM {
            return Err(Galat::TerlaluSering);
        }
        waktu.push(kini);
        Ok(())
    }

    // Jatah dipesan sebelum ruang dibuat (supaya permintaan serentak tidak lolos), jadi
    // dikembalikan bila pembuatannya gagal.
    fn batal(&self, alamat: &str) {
        let mut peta = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(waktu) = peta.get_mut(alamat) {
            waktu.pop();
        }
    }
}

// Hanya di Vercel header ini ditulis platform; di tempat lain klien bisa mengarangnya.
fn alamat<'a>(k: &Keadaan, header: &'a HeaderMap) -> &'a str {
    ["x-vercel-forwarded-for", "x-real-ip"]
        .iter()
        .filter(|_| k.di_vercel)
        .find_map(|nama| header.get(*nama)?.to_str().ok())
        .unwrap_or("bersama")
}

/// Membaca dan menyinkronkan lebih dulu, supaya angkanya mengikuti data dan hari ini (R4).
async fn ringkasan(k: &Keadaan, b: &db::ruang::Baris) -> Result<Json<Value>, Galat> {
    let mut ruang = Ruang::from(b);
    let mut tx = k.db.begin().await?;
    // Mode dan hari dibaca ulang di bawah kunci: `b` bisa sudah basi.
    let (mode, hari_ini) = db::laporan::kunci(&mut tx, ruang.id).await?;
    ruang.mode = Mode::dari(&mode);
    ruang.hari_ini = hari_ini;
    kasus::segarkan(&mut tx, &k.otak, &ruang).await?;
    let mut hasil = db::kasus::ringkasan(&mut tx, ruang.id).await?;
    hasil["jalan"] = db::jalan::terakhir(&mut tx, ruang.id).await?;
    hasil["jalan_periksa"] = db::jalan::periksa_terakhir(&mut tx, ruang.id).await?;
    tx.commit().await?;
    hasil["mode"] = json!(ruang.mode.nama());
    hasil["mode_ai"] = json!(k.otak.aktif());
    hasil["hari_ini"] = json!(ruang.hari_ini.to_string());
    hasil["kedaluwarsa"] = json!(b.kedaluwarsa.to_rfc3339());
    Ok(Json(hasil))
}

pub async fn lihat(State(k): State<Keadaan>, header: HeaderMap) -> Result<Response, Galat> {
    match cari(&k, &header).await? {
        Cari::Ada(b) => Ok(ringkasan(&k, &b).await?.into_response()),
        Cari::Dihapus => Ok(dihapus()),
        Cari::TanpaCookie => {
            let alamat = alamat(&k, &header);
            k.batas_ruang.catat(alamat)?;
            let mut acak = [0u8; 32];
            getrandom::fill(&mut acak).map_err(|_| Galat::Gangguan)?;
            let token: String = acak.iter().map(|b| format!("{b:02x}")).collect();
            let b = db::ruang::buat(&k.db, &Sha256::digest(&token))
                .await
                .inspect_err(|_| k.batas_ruang.batal(alamat))?;
            Ok((cookie(&token, UMUR_COOKIE), ringkasan(&k, &b).await?).into_response())
        }
    }
}

pub async fn hapus(State(k): State<Keadaan>, ruang: Ruang) -> Result<Response, Galat> {
    db::ruang::hapus(&k.db, ruang.id).await?;
    Ok((cookie("", 0), Json(json!({ "dihapus": true }))).into_response())
}

pub async fn bersih(State(k): State<Keadaan>, header: HeaderMap) -> Result<Json<Value>, Galat> {
    let kiriman = header
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    // Membandingkan sidik, bukan teksnya, supaya lama perbandingan tidak membocorkan rahasia.
    if k.cron_secret.is_empty() || Sha256::digest(kiriman) != Sha256::digest(&*k.cron_secret) {
        return Err(Galat::TidakAda);
    }
    let dihapus = db::ruang::bersihkan(&k.db).await?;
    anggaran::lepas_tertinggal(&k.db).await?;
    Ok(Json(json!({ "dihapus": dihapus })))
}
