//! Klien Responses API (AI Engineering bagian 2).

use super::{GalatOtak, Keluaran, Masukan, Pakai, Panggilan};
use reqwest::header::RETRY_AFTER;
use serde_json::{Value, json};
use std::{fmt, time::Duration};

pub const URL: &str = "https://api.openai.com/v1";
pub const MODEL: &str = "gpt-6-luna";
pub const BATAS_WAKTU: Duration = Duration::from_secs(30);
// Dua percobaan 30 detik ditambah jeda ini harus muat di batas fungsi.
const MAKS_JEDA: Duration = Duration::from_secs(5);
// Di atas ini harga masukan berlipat, sedangkan pembukuan memakai harga dasar.
const MAKS_TOKEN_MASUK: usize = 272_000;

#[derive(Clone)]
pub struct Luna {
    http: reqwest::Client,
    url: String,
    kunci: String,
    pub(super) model: String,
    pub(super) lama: Duration,
}

impl fmt::Debug for Luna {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Luna")
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

/// Yang harus dibukukan untuk satu percobaan.
pub(super) enum Tagih {
    Tidak,
    /// Token mungkin terpakai tetapi jumlahnya tidak diketahui.
    Pesanan,
    Pakai(Pakai),
}

pub(super) struct Coba {
    pub hasil: Result<Keluaran, GalatOtak>,
    pub tagih: Tagih,
    /// Jeda sebelum mencoba lagi; `None` berarti jangan diulang.
    pub ulang: Option<Duration>,
}

impl Luna {
    pub fn baru(url: &str, kunci: &str, model: &str, lama: Duration) -> Result<Self, GalatOtak> {
        // reqwest dibangun tanpa penyedia kripto supaya biner hanya memuat `ring` milik sqlx.
        // Galat berarti sudah terpasang.
        // Usang karena tanpa pertukaran kunci pasca-kuantum; gantinya aws-lc, penyedia kedua.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        Ok(Luna {
            http: reqwest::Client::builder()
                .timeout(lama)
                .build()
                .map_err(|_| {
                    eprintln!("ai: klien HTTP gagal dibuat, AI mati");
                    GalatOtak::Jaringan
                })?,
            url: url.into(),
            kunci: kunci.into(),
            model: model.into(),
            lama,
        })
    }

    pub(super) async fn sekali(&self, badan: &Value) -> Coba {
        let jeda = self.lama / 60;
        if (badan.to_string().len() - byte_gambar(badan)) / 3 > MAKS_TOKEN_MASUK {
            let galat = GalatOtak::Jawaban("masukan terlalu panjang");
            return gagal(galat, Tagih::Tidak, None);
        }
        let kiriman = self
            .http
            .post(format!("{}/responses", self.url))
            .bearer_auth(&self.kunci)
            .json(badan)
            .send()
            .await;
        // Galat reqwest sengaja tidak diteruskan: cukup jenisnya.
        let balasan = match kiriman {
            Ok(b) => b,
            Err(e) if e.is_builder() => return gagal(GalatOtak::Jaringan, Tagih::Tidak, None),
            Err(e) if e.is_connect() => {
                return gagal(GalatOtak::Jaringan, Tagih::Tidak, Some(jeda));
            }
            Err(e) => return gagal(sebab(&e), Tagih::Pesanan, Some(jeda)),
        };
        let kode = balasan.status().as_u16();
        if !balasan.status().is_success() {
            let tunggu = balasan
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok()?.parse().ok())
                .map(Duration::from_secs);
            if let Ok(v) = balasan.json::<Value>().await {
                // `message` tidak pernah dicatat: bisa mengutip kunci atau masukan.
                catat(&v, &["/error/code", "/error/param"]);
            }
            let ulang = (kode == 429 || kode >= 500)
                .then(|| tunggu.unwrap_or(jeda))
                .filter(|t| *t <= self.lama.min(MAKS_JEDA));
            return gagal(GalatOtak::Http(kode), Tagih::Tidak, ulang);
        }
        match balasan.json::<Value>().await {
            Ok(v) => urai(v),
            Err(e) => gagal(sebab(&e), Tagih::Pesanan, Some(jeda)),
        }
    }
}

fn catat(v: &Value, medan: &[&str]) {
    for m in medan {
        if let Some(isi) = v.pointer(m).and_then(Value::as_str) {
            eprintln!("ai: {m}={isi}");
        }
    }
}

// Gambar ditagih per petak, bukan per byte base64-nya (R32).
pub(super) fn byte_gambar(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.iter().map(byte_gambar).sum(),
        Value::Object(o) => o
            .iter()
            .map(|(k, v)| match v.as_str() {
                Some(url) if k == "image_url" => url.len(),
                _ => byte_gambar(v),
            })
            .sum(),
        _ => 0,
    }
}

fn sebab(e: &reqwest::Error) -> GalatOtak {
    if e.is_timeout() {
        GalatOtak::WaktuHabis
    } else {
        GalatOtak::Jaringan
    }
}

fn gagal(galat: GalatOtak, tagih: Tagih, ulang: Option<Duration>) -> Coba {
    Coba {
        hasil: Err(galat),
        tagih,
        ulang,
    }
}

pub(super) fn badan(model: &str, m: &Masukan) -> Value {
    let mut b = json!({
        "model": model,
        "instructions": m.instruksi,
        "input": m.item,
        "store": false,
        "parallel_tool_calls": false,
        "include": ["reasoning.encrypted_content"],
        "reasoning": { "effort": m.tujuan.effort() },
        "max_output_tokens": m.tujuan.maks_keluaran(),
    });
    if !m.alat.is_empty() {
        b["tools"] = m
            .alat
            .iter()
            .map(|a| {
                json!({ "type": "function", "name": a.nama, "description": a.keterangan,
                        "parameters": (a.parameter)(), "strict": true })
            })
            .collect();
    }
    if let Some(skema) = &m.skema {
        b["text"] = json!({ "format": { "type": "json_schema", "name": m.tujuan.nama(),
                                        "strict": true, "schema": skema } });
    }
    b
}

fn urai(mut v: Value) -> Coba {
    let angka = |p: &str| {
        v.pointer(p)
            .and_then(Value::as_u64)
            .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
    };
    let pakai = angka("/usage/input_tokens")
        .zip(angka("/usage/output_tokens"))
        .map(|(masuk, keluar)| Pakai {
            masuk,
            keluar,
            cache: angka("/usage/input_tokens_details/cached_tokens").unwrap_or(0),
            tulis_cache: angka("/usage/input_tokens_details/cache_write_tokens").unwrap_or(0),
        });
    let selesai = v["status"] == "completed";
    catat(&v, &["/incomplete_details/reason", "/error/code"]);
    let item = match v["output"].take() {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    let mut k = Keluaran {
        pakai: pakai.unwrap_or_default(),
        ..Default::default()
    };
    let mut ditolak = false;
    for i in &item {
        let teks_dari = |medan: &str| i[medan].as_str().unwrap_or_default().to_string();
        if i["type"] == "function_call" {
            k.panggilan = Some(Panggilan {
                call_id: teks_dari("call_id"),
                nama: teks_dari("name"),
                argumen: teks_dari("arguments"),
            });
        }
        for bagian in i["content"].as_array().into_iter().flatten() {
            ditolak |= bagian["type"] == "refusal";
            if bagian["type"] == "output_text" {
                k.teks
                    .get_or_insert_default()
                    .push_str(bagian["text"].as_str().unwrap_or_default());
            }
        }
    }
    k.item = item;
    Coba {
        hasil: if !selesai {
            Err(GalatOtak::Jawaban("tidak selesai"))
        } else if ditolak {
            Err(GalatOtak::Jawaban("ditolak model"))
        } else {
            Ok(k)
        },
        tagih: pakai.map_or(Tagih::Pesanan, Tagih::Pakai),
        ulang: None,
    }
}
