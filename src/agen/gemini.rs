//! Klien Gemini `generateContent` (R35). Bentuk `Masukan::item` dan `Keluaran::item` adalah
//! `contents[]` milik Gemini.

use super::{Alat, GalatOtak, Keluaran, Masukan, Pakai, Panggilan};
use reqwest::{
    header::{HeaderValue, RETRY_AFTER},
    redirect::Policy,
};
use serde_json::{Value, json};
use std::{fmt, time::Duration};

pub const URL: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const MODEL: &str = "gemini-3.5-flash-lite";
pub const BATAS_WAKTU: Duration = Duration::from_secs(30);
// Dua percobaan 30 detik ditambah jeda ini harus muat di batas fungsi.
const MAKS_JEDA: Duration = Duration::from_secs(5);
// Batas masukan model.
const MAKS_TOKEN_MASUK: usize = 1_048_576;

#[derive(Clone)]
pub struct Gemini {
    http: reqwest::Client,
    url: String,
    kunci: HeaderValue,
    pub(super) model: String,
    pub(super) lama: Duration,
}

impl fmt::Debug for Gemini {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gemini")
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

impl Gemini {
    pub fn baru(url: &str, kunci: &str, model: &str, lama: Duration) -> Result<Self, GalatOtak> {
        // reqwest dibangun tanpa penyedia kripto supaya biner hanya memuat `ring` milik sqlx.
        // Galat berarti sudah terpasang.
        // Usang karena tanpa pertukaran kunci pasca-kuantum; gantinya aws-lc, penyedia kedua.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut kunci = HeaderValue::from_str(kunci).map_err(|_| {
            eprintln!("ai: kunci tidak sah, AI mati");
            GalatOtak::Jaringan
        })?;
        kunci.set_sensitive(true);
        Ok(Gemini {
            http: reqwest::Client::builder()
                .timeout(lama)
                // Pengalihan akan membawa header kunci ke alamat lain.
                .redirect(Policy::none())
                .build()
                .map_err(|_| {
                    eprintln!("ai: klien HTTP gagal dibuat, AI mati");
                    GalatOtak::Jaringan
                })?,
            url: url.into(),
            kunci,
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
            .post(format!(
                "{}/models/{}:generateContent",
                self.url, self.model
            ))
            // Lewat header, bukan `?key=`: URL bisa tercatat di log.
            .header("x-goog-api-key", self.kunci.clone())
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
            let v = balasan.json::<Value>().await.unwrap_or_default();
            // `message` tidak pernah dicatat: bisa mengutip kunci atau masukan.
            catat(&v, &["/error/status"]);
            let rincian = || v["error"]["details"].as_array().into_iter().flatten();
            let kuota = || rincian().flat_map(|d| d["violations"].as_array().into_iter().flatten());
            for d in rincian() {
                catat(d, &["/reason", "/retryDelay"]);
            }
            for q in kuota() {
                catat(q, &["/quotaId", "/quotaValue"]);
            }
            if kode == 429 {
                // Kuota harian tidak pulih dengan menunggu; sisanya ditunggu oleh `putaran`.
                let harian = kuota().any(|q| {
                    q["quotaId"]
                        .as_str()
                        .is_some_and(|id| id.contains("PerDay"))
                });
                let galat = if harian {
                    GalatOtak::Http(kode)
                } else {
                    let diminta = rincian().find_map(|d| detik(d["retryDelay"].as_str()?));
                    GalatOtak::Penuh(Duration::from_secs(diminta.unwrap_or(60).clamp(1, 60)))
                };
                return gagal(galat, Tagih::Tidak, None);
            }
            let ulang = (kode >= 500)
                .then(|| tunggu.unwrap_or(jeda))
                .filter(|t| *t <= self.lama.min(MAKS_JEDA));
            return gagal(GalatOtak::Http(kode), Tagih::Tidak, ulang);
        }
        match balasan.json::<Value>().await {
            Ok(v) => {
                let mut coba = urai(v);
                // Balasan cacat sering hanya sekali: diulang sebelum pindah mode.
                if matches!(
                    coba.hasil,
                    Err(GalatOtak::Jawaban("tidak selesai" | "kosong"))
                ) {
                    coba.ulang = Some(jeda);
                }
                coba
            }
            Err(e) => gagal(sebab(&e), Tagih::Pesanan, Some(jeda)),
        }
    }
}

/// "37s" atau "37.5s". Google membulatkannya ke bawah, jadi diberi satu detik cadangan.
fn detik(teks: &str) -> Option<u64> {
    let utuh = teks.strip_suffix('s')?.split('.').next()?;
    utuh.parse::<u64>().ok().map(|n| n.saturating_add(1))
}

fn catat(v: &Value, medan: &[&str]) {
    for m in medan {
        if let Some(isi) = v.pointer(m).and_then(Value::as_str) {
            eprintln!("ai: {m}={isi}");
        }
    }
}

// Gambar ditagih per gambar, bukan per byte base64-nya (R32).
pub(super) fn byte_gambar(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.iter().map(byte_gambar).sum(),
        Value::Object(o) => o
            .iter()
            .map(|(k, v)| match v["data"].as_str() {
                Some(data) if k == "inlineData" => data.len(),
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

pub fn pesan_pengguna(teks: &str) -> Value {
    json!({ "role": "user", "parts": [{ "text": teks }] })
}

/// `data` sudah base64.
pub fn pesan_gambar(tipe: &str, data: &str) -> Value {
    json!({ "role": "user", "parts": [{ "inlineData": { "mimeType": tipe, "data": data } }] })
}

pub(super) fn hasil_alat(p: &Panggilan, hasil: &Value) -> Value {
    let mut r = json!({ "name": p.nama, "response": hasil });
    if !p.call_id.is_empty() {
        r["id"] = json!(p.call_id);
    }
    json!({ "role": "user", "parts": [{ "functionResponse": r }] })
}

// `parametersJsonSchema` menerima JSON Schema apa adanya (`additionalProperties`, tipe
// `["string","null"]`, enum); medan lama `parameters` tidak.
fn deklarasi(a: &Alat) -> Value {
    json!({ "name": a.nama, "description": a.keterangan, "parametersJsonSchema": (a.parameter)() })
}

pub(super) fn badan(m: &Masukan) -> Value {
    let mut b = json!({
        "systemInstruction": { "parts": [{ "text": m.instruksi }] },
        "contents": m.item,
        "generationConfig": {
            "maxOutputTokens": m.tujuan.maks_keluaran(),
            "thinkingConfig": { "thinkingLevel": m.tujuan.effort() },
        },
    });
    if !m.alat.is_empty() {
        let daftar: Vec<Value> = m.alat.iter().map(deklarasi).collect();
        b["tools"] = json!([{ "functionDeclarations": daftar }]);
    }
    if let Some(skema) = &m.skema {
        b["generationConfig"]["responseMimeType"] = json!("application/json");
        b["generationConfig"]["responseJsonSchema"] = skema.clone();
    }
    b
}

fn urai(mut v: Value) -> Coba {
    let angka = |medan: &str| {
        v["usageMetadata"][medan]
            .as_u64()
            .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
    };
    let pakai = angka("promptTokenCount").map(|masuk| Pakai {
        masuk,
        // Token berpikir ditagih sebagai keluaran.
        keluar: angka("candidatesTokenCount")
            .unwrap_or(0)
            .saturating_add(angka("thoughtsTokenCount").unwrap_or(0)),
        cache: angka("cachedContentTokenCount").unwrap_or(0),
    });
    let alasan = v["candidates"][0]["finishReason"].as_str().unwrap_or("");
    let selesai = alasan == "STOP";
    let ditolak = v["promptFeedback"]["blockReason"].is_string()
        || [
            "SAFETY",
            "RECITATION",
            "PROHIBITED_CONTENT",
            "SPII",
            "BLOCKLIST",
        ]
        .contains(&alasan);
    if !selesai {
        catat(
            &v,
            &["/candidates/0/finishReason", "/promptFeedback/blockReason"],
        );
    }
    let mut isi = v["candidates"][0]["content"].take();
    let mut k = Keluaran {
        pakai: pakai.unwrap_or_default(),
        ..Default::default()
    };
    if let Some(bagian) = isi["parts"].as_array_mut() {
        // Satu alat per giliran: panggilan sesudah yang pertama dibuang dari riwayat juga,
        // supaya tiap `functionCall` yang dikirim ulang punya balasannya. Tanda pikiran
        // (`thoughtSignature`) menempel di panggilan pertama.
        let mut sudah = false;
        bagian.retain(|p| p.get("functionCall").is_none() || !std::mem::replace(&mut sudah, true));
        for p in bagian.iter() {
            if let Some(f) = p.get("functionCall") {
                let teks_dari = |medan: &str| f[medan].as_str().unwrap_or_default().to_string();
                k.panggilan = Some(Panggilan {
                    call_id: teks_dari("id"),
                    nama: teks_dari("name"),
                    argumen: f.get("args").map_or("{}".into(), Value::to_string),
                });
            } else if p["thought"] != true
                && let Some(t) = p["text"].as_str()
            {
                k.teks.get_or_insert_default().push_str(t);
            }
        }
        if !bagian.is_empty() {
            k.item = vec![isi];
        }
    }
    Coba {
        hasil: if ditolak {
            Err(GalatOtak::Jawaban("ditolak model"))
        } else if !selesai {
            Err(GalatOtak::Jawaban("tidak selesai"))
        } else if k.teks.is_none() && k.panggilan.is_none() {
            Err(GalatOtak::Jawaban("kosong"))
        } else {
            Ok(k)
        },
        tagih: pakai.map_or(Tagih::Pesanan, Tagih::Pakai),
        ulang: None,
    }
}
