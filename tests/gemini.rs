mod bersama;

use axum::{
    Json, Router,
    extract::DefaultBodyLimit,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
};
use bersama::{RAHASIA, keadaan, minta_lengkap};
use futures_util::StreamExt;
use penagih_hak::{
    agen::{
        Alat, GalatOtak, Keluaran, Masukan, Otak, Pakai, Panggilan, Rekaman, Tujuan, alat,
        anggaran::panggil_berbayar,
        baca::baca_semua,
        gemini::{self, Gemini},
        putaran::{self, JenisJalan, Peristiwa},
    },
    aplikasi, db,
    rute::ruang::{Mode, Ruang},
    simulasi,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use uuid::Uuid;

const KUNCI: &str = "AIza-uji-RAHASIA-JANGAN-BOCOR";
const MODEL: &str = "gemini-3.5-flash-lite";

#[derive(Clone)]
struct Balasan {
    kode: u16,
    retry_after: Option<&'static str>,
    /// Balasan ditahan sampai uji memberi izin, supaya tidak bergantung pada jeda waktu.
    tahan: Option<Arc<Semaphore>>,
    badan: Value,
}

fn bagian(parts: Value) -> Balasan {
    Balasan {
        kode: 200,
        retry_after: None,
        tahan: None,
        badan: json!({
            "candidates": [{ "content": { "role": "model", "parts": parts },
                             "finishReason": "STOP" }],
            "usageMetadata": {
                "promptTokenCount": 1000,
                "cachedContentTokenCount": 400,
                "candidatesTokenCount": 150,
                "thoughtsTokenCount": 50,
                "totalTokenCount": 1200
            }
        }),
    }
}

fn ok() -> Balasan {
    bagian(json!([{ "text": "halo", "thoughtSignature": "tanda-teks" }]))
}

fn fungsi(nama: &str, argumen: Value) -> Balasan {
    bagian(
        json!([{ "functionCall": { "name": nama, "args": argumen, "id": format!("id-{nama}") },
                    "thoughtSignature": format!("tanda-{nama}") }]),
    )
}

fn tertahan() -> (Balasan, Arc<Semaphore>) {
    let pintu = Arc::new(Semaphore::new(0));
    let b = Balasan {
        tahan: Some(pintu.clone()),
        ..ok()
    };
    (b, pintu)
}

fn galat(kode: u16) -> Balasan {
    Balasan {
        kode,
        badan: json!({ "error": { "code": kode, "message": format!("kunci salah {KUNCI}"),
                                  "status": "STATUS_UJI" } }),
        ..ok()
    }
}

/// Bentuk badan 429 dari Google: `QuotaFailure` lalu `RetryInfo`.
fn penuh(kuota: &str, jeda: &str) -> Balasan {
    let mut b = galat(429);
    b.badan["error"]["details"] = json!([
        { "@type": "type.googleapis.com/google.rpc.QuotaFailure",
          "violations": [{ "quotaId": kuota, "quotaValue": "15" }] },
        { "@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": jeda }
    ]);
    b
}

const PER_MENIT: &str = "GenerateRequestsPerMinutePerProjectPerModel-FreeTier";
const PER_HARI: &str = "GenerateRequestsPerDayPerProjectPerModel-FreeTier";

type Diterima = Arc<Mutex<Vec<(HeaderMap, Value)>>>;

/// Server pengganti Gemini. Balasan dipakai berurutan; yang terakhir diulang.
async fn palsu(balasan: Vec<Balasan>) -> (String, Diterima) {
    let diterima: Diterima = Default::default();
    let catat = diterima.clone();
    let app = Router::new()
        .route(
            "/models/gemini-3.5-flash-lite:generateContent",
            post(
                move |header: HeaderMap, Json(badan): Json<Value>| async move {
                    let b = {
                        let mut catat = catat.lock().unwrap();
                        catat.push((header, badan));
                        balasan[(catat.len() - 1).min(balasan.len() - 1)].clone()
                    };
                    if let Some(pintu) = &b.tahan {
                        pintu.acquire().await.unwrap().forget();
                    }
                    let mut r =
                        (StatusCode::from_u16(b.kode).unwrap(), Json(b.badan)).into_response();
                    if let Some(v) = b.retry_after {
                        r.headers_mut().insert("retry-after", v.parse().unwrap());
                    }
                    r
                },
            ),
        )
        .layer(DefaultBodyLimit::disable());
    let pendengar = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", pendengar.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(pendengar, app).await.unwrap() });
    (url, diterima)
}

/// Menunggu keadaan, bukan jeda tetap: mesin yang sibuk hanya membuatnya lebih lama.
async fn tunggu_sampai(mut sudah: impl AsyncFnMut() -> bool) {
    let mulai = Instant::now();
    while !sudah().await {
        assert!(mulai.elapsed() < Duration::from_secs(60), "tidak terjadi");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn otak(url: &str, lama: u64) -> Otak {
    Otak::Gemini(Gemini::baru(url, KUNCI, MODEL, Duration::from_millis(lama)).unwrap())
}

const ALAT: &[Alat] = &[Alat {
    nama: "selesai",
    keterangan: "Tutup pekerjaan",
    parameter: || {
        json!({ "type": "object", "additionalProperties": false, "required": ["ringkasan"],
                "properties": { "ringkasan": { "type": "string" },
                                "nomor": { "type": ["string", "null"] },
                                "jenis": { "type": "string", "enum": ["a", "b"] } } })
    },
}];

fn masukan(tujuan: Tujuan) -> Masukan {
    Masukan {
        tujuan,
        instruksi: "Baca.",
        item: vec![gemini::pesan_pengguna("pesan")],
        alat: &[],
        skema: None,
    }
}

async fn ruang(db: &PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO ruang (sidik_token) VALUES (sha256(gen_random_uuid()::text::bytea)) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// (terpakai, dipesan, ai_nusd ruang)
async fn buku(db: &PgPool, ruang: Uuid) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT terpakai, dipesan, (SELECT ai_nusd FROM ruang WHERE id = $1) FROM anggaran_ai",
    )
    .bind(ruang)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn jalankan(db: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(db).await.unwrap();
}

/// Besar pesanan untuk satu `masukan`, dibaca selagi panggilannya ditahan.
async fn besar_pesanan(db: &PgPool) -> i64 {
    let (b, pintu) = tertahan();
    let (url, d) = palsu(vec![b]).await;
    let r = ruang(db).await;
    let o = otak(&url, 60_000);
    let (hasil, besar) = tokio::join!(panggil_berbayar(db, r, &o, masukan(Tujuan::Baca)), async {
        tunggu_sampai(async || d.lock().unwrap().len() == 1).await;
        let besar = buku(db, r).await.2;
        pintu.add_permits(1);
        besar
    });
    hasil.unwrap();
    jalankan(db, "UPDATE anggaran_ai SET terpakai = 0").await;
    jalankan(db, "DELETE FROM pemakaian_ai").await;
    besar
}

#[tokio::test]
async fn badan_permintaan_benar() {
    let (url, diterima) = palsu(vec![ok()]).await;
    let o = otak(&url, 30_000);
    let skema = json!({ "type": "object", "additionalProperties": false, "required": [], "properties": {} });
    let k = o
        .panggil(Masukan {
            skema: Some(skema.clone()),
            ..masukan(Tujuan::Baca)
        })
        .await
        .unwrap();
    assert_eq!(k.teks.as_deref(), Some("halo"));
    assert_eq!(k.item, vec![ok().badan["candidates"][0]["content"].clone()]);
    assert!(k.panggilan.is_none());
    assert_eq!(
        k.pakai,
        Pakai {
            masuk: 1000,
            cache: 400,
            keluar: 200
        }
    );
    o.panggil(Masukan {
        alat: ALAT,
        ..masukan(Tujuan::Selidik)
    })
    .await
    .unwrap();
    o.panggil(masukan(Tujuan::BacaGambar)).await.unwrap();

    let d = diterima.lock().unwrap();
    assert_eq!(d[0].0["x-goog-api-key"], KUNCI);
    assert!(d[0].0.get("authorization").is_none());
    for (_, b) in d.iter() {
        assert_eq!(
            b["systemInstruction"],
            json!({ "parts": [{ "text": "Baca." }] })
        );
        assert_eq!(
            b["contents"],
            json!([{ "role": "user", "parts": [{ "text": "pesan" }] }])
        );
    }
    let harapan = [("low", 1500), ("medium", 2500), ("low", 2000)];
    for ((_, b), (effort, maks)) in d.iter().zip(harapan) {
        let c = &b["generationConfig"];
        assert_eq!(c["thinkingConfig"]["thinkingLevel"], effort);
        assert_eq!(c["maxOutputTokens"], maks);
    }
    assert!(d[0].1.get("tools").is_none());
    let c = &d[0].1["generationConfig"];
    assert_eq!(c["responseMimeType"], "application/json");
    assert_eq!(c["responseJsonSchema"], skema);
    assert!(
        d[1].1["generationConfig"]
            .get("responseJsonSchema")
            .is_none()
    );
}

#[tokio::test]
async fn skema_alat_diterjemahkan() {
    let (url, d) = palsu(vec![ok()]).await;
    let o = otak(&url, 30_000);
    for daftar in [ALAT, alat::DAFTAR] {
        o.panggil(Masukan {
            alat: daftar,
            ..masukan(Tujuan::Selidik)
        })
        .await
        .unwrap();
    }
    let d = d.lock().unwrap();
    for ((_, b), daftar) in d.iter().zip([ALAT, alat::DAFTAR]) {
        let kirim = b["tools"][0]["functionDeclarations"].as_array().unwrap();
        assert_eq!(kirim.len(), daftar.len());
        for (k, a) in kirim.iter().zip(daftar) {
            // `parametersJsonSchema`: JSON Schema apa adanya. Medan `parameters` menolak
            // `additionalProperties` dan tipe larik.
            assert_eq!(
                *k,
                json!({ "name": a.nama, "description": a.keterangan,
                        "parametersJsonSchema": (a.parameter)() })
            );
        }
    }
}

#[tokio::test]
async fn panggilan_alat_dibaca() {
    let (url, _) = palsu(vec![fungsi("selesai", json!({ "ringkasan": "x" }))]).await;
    let k = otak(&url, 30_000)
        .panggil(masukan(Tujuan::Selidik))
        .await
        .unwrap();
    let p = k.panggilan.unwrap();
    assert_eq!(
        (p.call_id.as_str(), p.nama.as_str(), p.argumen.as_str()),
        ("id-selesai", "selesai", "{\"ringkasan\":\"x\"}")
    );
}

#[tokio::test]
async fn dua_panggilan_hanya_yang_pertama() {
    let dua = bagian(json!([
        { "functionCall": { "name": "lihat_pesanan", "args": {}, "id": "satu" },
          "thoughtSignature": "tanda" },
        { "functionCall": { "name": "cari_pesan", "args": {}, "id": "dua" } }
    ]));
    let (url, _) = palsu(vec![dua.clone()]).await;
    let k = otak(&url, 30_000)
        .panggil(masukan(Tujuan::Selidik))
        .await
        .unwrap();
    assert_eq!(k.panggilan.unwrap().call_id, "satu");
    // Yang kedua tidak akan pernah dibalas, jadi tidak boleh ikut ke riwayat.
    let parts = &dua.badan["candidates"][0]["content"]["parts"];
    assert_eq!(
        k.item,
        vec![json!({ "role": "model", "parts": [parts[0]] })]
    );
}

#[tokio::test]
async fn tanda_pikiran_dikirim_ulang_persis() {
    let (url, d) = palsu(vec![fungsi("selesai", json!({})), ok()]).await;
    let o = otak(&url, 30_000);
    let mut m = masukan(Tujuan::Selidik);
    let k = o.panggil(m.clone()).await.unwrap();
    m.item.extend(k.item);
    o.panggil(m).await.unwrap();
    assert_eq!(
        d.lock().unwrap()[1].1["contents"][1],
        json!({ "role": "model", "parts": [{
            "functionCall": { "name": "selesai", "args": {}, "id": "id-selesai" },
            "thoughtSignature": "tanda-selesai" }] })
    );
}

#[tokio::test]
async fn kuota_menit_penuh_kuota_hari_galat() {
    for (balasan, detik) in [
        (penuh(PER_MENIT, "37s"), 38),
        (penuh(PER_MENIT, "12.4s"), 13),
        // Tanpa rincian dianggap batas menit; `putaran` yang membatasi banyaknya.
        (galat(429), 60),
    ] {
        let (url, d) = palsu(vec![balasan, ok()]).await;
        let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
        assert!(
            matches!(hasil, Err(GalatOtak::Penuh(j)) if j == Duration::from_secs(detik)),
            "{hasil:?}"
        );
        assert_eq!(d.lock().unwrap().len(), 1);
    }
    let (url, d) = palsu(vec![penuh(PER_HARI, "37s"), ok()]).await;
    let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(429))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn coba_ulang_sekali_untuk_500() {
    for kode in [500, 503] {
        let (url, d) = palsu(vec![galat(kode), ok()]).await;
        assert!(
            otak(&url, 30_000)
                .panggil(masukan(Tujuan::Baca))
                .await
                .is_ok()
        );
        assert_eq!(d.lock().unwrap().len(), 2);

        let (url, d) = palsu(vec![galat(kode)]).await;
        let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
        assert!(
            matches!(hasil, Err(GalatOtak::Http(k)) if k == kode),
            "{hasil:?}"
        );
        assert_eq!(d.lock().unwrap().len(), 2);
    }

    // Retry-After ditunggu bila muat di batas waktu, dan tidak mengulang bila tidak muat.
    let tunggu = Balasan {
        retry_after: Some("1"),
        ..galat(503)
    };
    let (url, d) = palsu(vec![tunggu.clone(), ok()]).await;
    let mulai = Instant::now();
    assert!(
        otak(&url, 30_000)
            .panggil(masukan(Tujuan::Baca))
            .await
            .is_ok()
    );
    assert!(mulai.elapsed() >= Duration::from_secs(1));
    assert_eq!(d.lock().unwrap().len(), 2);

    let (url, d) = palsu(vec![tunggu, ok()]).await;
    let hasil = otak(&url, 900).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(503))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn retry_after_lebih_dari_5_detik_tidak_ditunggu() {
    let lama = Balasan {
        retry_after: Some("20"),
        ..galat(503)
    };
    let (url, d) = palsu(vec![lama, ok()]).await;
    let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(503))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn masukan_terlalu_panjang_tidak_dikirim() {
    let (url, d) = palsu(vec![ok()]).await;
    let o = otak(&url, 30_000);
    let besar = "a".repeat(3 * 1_048_576);
    let mut m = masukan(Tujuan::Baca);
    m.item = vec![gemini::pesan_pengguna(&besar)];
    let hasil = o.panggil(m).await;
    assert!(matches!(hasil, Err(GalatOtak::Jawaban(_))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 0);

    // Base64 gambar bukan ukuran tokennya (R32).
    let mut m = masukan(Tujuan::BacaGambar);
    m.item = vec![gemini::pesan_gambar("image/png", &besar)];
    assert!(o.panggil(m).await.is_ok());
}

#[test]
fn debug_keluaran_tanpa_isi() {
    let k = Keluaran {
        item: vec![json!({ "content": "ISI-RAHASIA" })],
        teks: Some("ISI-RAHASIA".into()),
        panggilan: Some(Panggilan {
            call_id: "c".into(),
            nama: "selesai".into(),
            argumen: "ISI-RAHASIA".into(),
        }),
        pakai: Pakai::default(),
    };
    let teks = format!("{k:?}");
    assert!(teks.contains("selesai") && teks.contains("masuk"), "{teks}");
    assert!(!teks.contains("ISI-RAHASIA"), "{teks}");
}

#[tokio::test]
async fn tidak_mengulang_400() {
    let (url, d) = palsu(vec![galat(400), ok()]).await;
    let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(400))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn waktu_habis_30_detik() {
    // Nilai produksi 30 detik (TRD 2); di sini dipendekkan.
    assert_eq!(gemini::BATAS_WAKTU, Duration::from_secs(30));
    let (url, d) = palsu(vec![tertahan().0]).await;
    let hasil = otak(&url, 1000).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::WaktuHabis)), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 2);
}

#[sqlx::test]
async fn biaya_dihitung_nanodolar(db: PgPool) {
    let pakai = Pakai {
        masuk: 1000,
        cache: 400,
        keluar: 200,
    };
    // 600 x 300 + 400 x 30 + 200 x 2500.
    assert_eq!(pakai.biaya(), 692_000);

    let (url, _) = palsu(vec![ok()]).await;
    let r = ruang(&db).await;
    panggil_berbayar(&db, r, &otak(&url, 30_000), masukan(Tujuan::Baca))
        .await
        .unwrap();
    assert_eq!(buku(&db, r).await, (692_000, 0, 692_000));
    let baris: (Uuid, String, String, i32, i32, i32, i64) = sqlx::query_as(
        "SELECT ruang_id, tujuan, model, token_masuk, token_cache, token_keluar, biaya
         FROM pemakaian_ai",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        baris,
        (r, "baca".into(), MODEL.into(), 1000, 400, 200, 692_000)
    );
}

#[sqlx::test]
async fn jawaban_terpotong_tetap_ditagih(db: PgPool) {
    let mut b = ok();
    b.badan["candidates"][0]["finishReason"] = json!("MAX_TOKENS");
    let (url, d) = palsu(vec![b]).await;
    let r = ruang(&db).await;
    let hasil = panggil_berbayar(&db, r, &otak(&url, 30_000), masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Jawaban(_))), "{hasil:?}");
    assert_eq!(buku(&db, r).await, (2 * 692_000, 0, 2 * 692_000));
    assert_eq!(d.lock().unwrap().len(), 2);
}

#[sqlx::test]
async fn ditolak_tidak_ditagih_habis_waktu_ditagih_penuh(db: PgPool) {
    let (url, _) = palsu(vec![galat(400)]).await;
    let r = ruang(&db).await;
    let _ = panggil_berbayar(&db, r, &otak(&url, 30_000), masukan(Tujuan::Baca)).await;
    assert_eq!(buku(&db, r).await, (0, 0, 0));
    // Tidak ada yang mendengarkan: permintaan tidak pernah sampai.
    let _ = panggil_berbayar(
        &db,
        r,
        &otak("http://127.0.0.1:1", 30_000),
        masukan(Tujuan::Baca),
    )
    .await;
    assert_eq!(buku(&db, r).await, (0, 0, 0));

    let besar = besar_pesanan(&db).await;
    // Teks masukan uji kecil, jadi pesanan didominasi 1500 token keluar x 2500.
    assert!((3_750_000..3_850_000).contains(&besar), "{besar}");
}

#[sqlx::test]
async fn dibatalkan_tetap_dibukukan(db: PgPool) {
    let (b, pintu) = tertahan();
    let (url, d) = palsu(vec![b]).await;
    let r = ruang(&db).await;
    let o = otak(&url, 60_000);
    tokio::select! {
        _ = panggil_berbayar(&db, r, &o, masukan(Tujuan::Baca)) => panic!("belum dibalas"),
        () = tunggu_sampai(async || d.lock().unwrap().len() == 1) => {}
    }
    assert!(buku(&db, r).await.1 > 0);
    pintu.add_permits(1);
    tunggu_sampai(async || buku(&db, r).await == (692_000, 0, 692_000)).await;
}

#[sqlx::test]
async fn anggaran_habis_tidak_memanggil(db: PgPool) {
    jalankan(&db, "UPDATE anggaran_ai SET batas = 1").await;
    let (url, d) = palsu(vec![ok()]).await;
    let r = ruang(&db).await;
    let hasil = panggil_berbayar(&db, r, &otak(&url, 30_000), masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::AnggaranHabis)), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 0);
    assert_eq!(buku(&db, r).await, (0, 0, 0));
}

/// 20 panggilan sekaligus; balasan baru dilepas setelah semuanya lolos atau ditolak anggaran.
async fn dua_puluh(db: &PgPool, ruang: Uuid) -> (usize, usize) {
    let (b, pintu) = tertahan();
    let (url, d) = palsu(vec![b]).await;
    let o = otak(&url, 60_000);
    let semua: Vec<_> = (0..20)
        .map(|_| {
            let (db, o) = (db.clone(), o.clone());
            tokio::spawn(
                async move { panggil_berbayar(&db, ruang, &o, masukan(Tujuan::Baca)).await },
            )
        })
        .collect();
    tunggu_sampai(async || {
        semua.iter().filter(|t| t.is_finished()).count() + d.lock().unwrap().len() == 20
    })
    .await;
    pintu.add_permits(20);
    let mut berhasil = 0;
    for t in semua {
        match t.await.unwrap() {
            Ok(_) => berhasil += 1,
            Err(GalatOtak::AnggaranHabis) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
    let dikirim = d.lock().unwrap().len();
    (berhasil, dikirim)
}

#[sqlx::test]
async fn dua_puluh_panggilan_bersamaan_tidak_melewati_batas(db: PgPool) {
    let besar = besar_pesanan(&db).await;
    sqlx::query("UPDATE anggaran_ai SET batas = $1")
        .bind(3 * besar)
        .execute(&db)
        .await
        .unwrap();
    let r = ruang(&db).await;
    assert_eq!(dua_puluh(&db, r).await, (3, 3));
    assert_eq!(buku(&db, r).await, (3 * 692_000, 0, 3 * 692_000));
}

#[sqlx::test]
async fn batas_ruang_300_juta_nanodolar(db: PgPool) {
    let besar = besar_pesanan(&db).await;
    let r = ruang(&db).await;
    sqlx::query("UPDATE ruang SET ai_nusd = 300000000 - $1 WHERE id = $2")
        .bind(2 * besar)
        .bind(r)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(dua_puluh(&db, r).await, (2, 2));
    let (terpakai, dipesan, ruang_nusd) = buku(&db, r).await;
    assert_eq!((terpakai, dipesan), (2 * 692_000, 0));
    assert!(ruang_nusd <= 300_000_000);
    // Ruang lain tidak ikut tertahan.
    let lain = ruang(&db).await;
    let (url, _) = palsu(vec![ok()]).await;
    assert!(
        panggil_berbayar(&db, lain, &otak(&url, 30_000), masukan(Tujuan::Baca))
            .await
            .is_ok()
    );
}

#[sqlx::test]
async fn bersih_melepas_pesanan_tertinggal(db: PgPool) {
    jalankan(&db, "UPDATE anggaran_ai SET terpakai = 700, dipesan = 5000").await;
    let app = aplikasi(keadaan(db.clone()));
    let otorisasi = format!("Bearer {RAHASIA}");
    let bersih = async || {
        let header = [("authorization", otorisasi.as_str())];
        minta_lengkap(app.clone(), "GET", "/api/tugas/bersih", &header, "")
            .await
            .0
    };
    let angka = "SELECT terpakai, dipesan FROM anggaran_ai";
    assert_eq!(bersih().await, 200);
    let a: (i64, i64) = sqlx::query_as(angka).fetch_one(&db).await.unwrap();
    assert_eq!(a, (700, 0));

    // Pesanan yang baru saja dibuat mungkin milik panggilan yang masih berjalan.
    let (b, pintu) = tertahan();
    let (url, d) = palsu(vec![b]).await;
    let r = ruang(&db).await;
    let o = otak(&url, 60_000);
    let (hasil, sisa) = tokio::join!(panggil_berbayar(&db, r, &o, masukan(Tujuan::Baca)), async {
        tunggu_sampai(async || d.lock().unwrap().len() == 1).await;
        bersih().await;
        let sisa = buku(&db, r).await.1;
        pintu.add_permits(1);
        sisa
    });
    hasil.unwrap();
    assert!(sisa > 0);
    assert_eq!(buku(&db, r).await, (700 + 692_000, 0, 692_000));
}

#[tokio::test]
async fn kunci_api_tidak_masuk_log_atau_galat() {
    // Log ditulis ke stderr, yang hanya bisa diperiksa dari luar proses.
    if std::env::var_os("UJI_ANAK").is_none() {
        let keluaran = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "kunci_api_tidak_masuk_log_atau_galat",
                "--exact",
                "--nocapture",
            ])
            .env("UJI_ANAK", "1")
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&keluaran.stderr).into_owned()
            + &String::from_utf8_lossy(&keluaran.stdout);
        assert!(keluaran.status.success(), "{log}");
        assert!(log.contains("ai: "), "tidak ada log untuk diperiksa: {log}");
        assert!(!log.contains("BOCOR"), "{log}");
        for ada in ["STATUS_UJI", "MAX_TOKENS", PER_MENIT, "retryDelay=9s"] {
            assert!(log.contains(ada), "{ada}: {log}");
        }
        assert!(!log.contains("pesan-penjual-pribadi"), "{log}");
        return;
    }
    let mut m = masukan(Tujuan::Baca);
    m.item = vec![gemini::pesan_pengguna("pesan-penjual-pribadi")];
    let (url, _) = palsu(vec![galat(401)]).await;
    let o = otak(&url, 30_000);
    let galat_balik = o.panggil(m.clone()).await.unwrap_err();
    assert!(!format!("{galat_balik:?}").contains("BOCOR"));
    assert!(!format!("{o:?}").contains("BOCOR"));
    let mut terpotong = ok();
    terpotong.badan["candidates"][0]["finishReason"] = json!("MAX_TOKENS");
    let (url_potong, _) = palsu(vec![terpotong]).await;
    assert!(otak(&url_potong, 30_000).panggil(m.clone()).await.is_err());
    let (url_penuh, _) = palsu(vec![penuh(PER_MENIT, "9s")]).await;
    assert!(otak(&url_penuh, 30_000).panggil(m).await.is_err());
    // Kunci yang tidak bisa jadi header: galatnya tidak boleh mengutipnya.
    let rusak = Gemini::baru(&url, "BOCOR\n", MODEL, Duration::from_secs(30)).unwrap_err();
    assert!(!format!("{rusak:?}").contains("BOCOR"));
}

/// `cargo test --test gemini -- --ignored panggilan_sungguhan --nocapture` (kunci dari `.env`).
#[tokio::test]
#[ignore = "memanggil Gemini sungguhan dan memakai kuota"]
async fn panggilan_sungguhan() {
    dotenvy::dotenv().ok();
    let kunci = std::env::var("GEMINI_API_KEY").unwrap_or_default();
    let kunci = kunci.trim();
    assert!(
        !kunci.is_empty(),
        "GEMINI_API_KEY kosong: isi di .env, tidak ada yang diuji"
    );
    let model = std::env::var("MODEL_AI")
        .ok()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| gemini::MODEL.into());
    let o = Otak::Gemini(Gemini::baru(gemini::URL, kunci, &model, gemini::BATAS_WAKTU).unwrap());
    let panggil = async |nama: &str, m: Masukan| {
        let mulai = Instant::now();
        let k = o.panggil(m).await.unwrap();
        println!(
            "{nama}: pakai {:?}, biaya {} nanodolar, lama {} ms",
            k.pakai,
            k.pakai.biaya(),
            mulai.elapsed().as_millis()
        );
        assert!(k.pakai.masuk > 0);
        k
    };

    // Skema berbentuk sama dengan milik Pembaca: tipe larik, enum, `additionalProperties`.
    let skema = json!({ "type": "object", "additionalProperties": false, "required": ["jawab", "nomor"],
        "properties": { "jawab": { "type": "string", "enum": ["ya", "tidak"] },
                        "nomor": { "type": ["string", "null"] } } });
    let k = panggil(
        "baca",
        Masukan {
            skema: Some(skema),
            ..masukan(Tujuan::Baca)
        },
    )
    .await;
    let isi: Value = serde_json::from_str(&k.teks.unwrap()).unwrap();
    assert!(isi["jawab"].is_string(), "{isi}");

    // Bentuk paling berisiko: semua deklarasi alat, lalu item keluaran (dengan tanda pikiran)
    // dikirim ulang apa adanya.
    let mut m = Masukan {
        instruksi: "Panggil alat buat_rencana dengan tiga langkah pendek. Setelah hasilnya datang, panggil selesai.",
        alat: alat::DAFTAR,
        ..masukan(Tujuan::Selidik)
    };
    let k = panggil("alat 1", m.clone()).await;
    let p = k.panggilan.expect("alat tidak dipanggil");
    m.item.extend(k.item);
    m.item
        .push(json!({ "role": "user", "parts": [{ "functionResponse": {
        "id": p.call_id, "name": p.nama, "response": { "teks": "tersimpan" } } }] }));
    let k = panggil("alat 2", m).await;
    assert!(k.teks.is_some() || k.panggilan.is_some());
}

#[sqlx::test]
async fn lunasi_diulang_sekali(db: PgPool) {
    let (url, _) = palsu(vec![ok()]).await;
    let r = ruang(&db).await;
    // Urutan (sequence) tidak ikut dibatalkan, jadi hanya percobaan pertama yang gagal.
    for sql in [
        "CREATE SEQUENCE sekali",
        "CREATE FUNCTION gagal() RETURNS trigger LANGUAGE plpgsql AS
         $$ BEGIN IF nextval('sekali') = 1 THEN RAISE 'gagal'; END IF; RETURN NEW; END $$",
        "CREATE TRIGGER gagal BEFORE UPDATE ON pemakaian_ai FOR EACH ROW EXECUTE FUNCTION gagal()",
    ] {
        jalankan(&db, sql).await;
    }
    panggil_berbayar(&db, r, &otak(&url, 30_000), masukan(Tujuan::Baca))
        .await
        .unwrap();
    let (terpakai, dipesan, ruang) = buku(&db, r).await;
    assert!(terpakai > 0 && terpakai == ruang);
    assert_eq!(dipesan, 0);
}

async fn contoh(db: &PgPool) -> Ruang {
    let id = ruang(db).await;
    let mut tx = db.begin().await.unwrap();
    simulasi::isi_toko_contoh(&mut tx, id).await.unwrap();
    tx.commit().await.unwrap();
    Ruang {
        id,
        mode: Mode::Contoh,
        hari_ini: simulasi::HARI_INI,
    }
}

async fn satu_putaran(k: &penagih_hak::Keadaan, ruang: &Ruang, jalan: Uuid) -> Vec<Peristiwa> {
    let aliran = putaran::lanjut(k, ruang, jalan).await.unwrap();
    tokio::time::timeout(Duration::from_secs(60), aliran.collect())
        .await
        .expect("aliran tidak selesai")
}

/// (mode, jumlah langkah, pesan belum dibaca)
async fn keadaan_jalan(db: &PgPool, ruang: &Ruang, jalan: Uuid) -> (Value, usize, usize) {
    let mut c = db.acquire().await.unwrap();
    let j = db::jalan::lihat(&mut c, ruang.id, jalan).await.unwrap();
    let unread = db::kasus::pesan_belum_dibaca(&mut c, ruang.id)
        .await
        .unwrap();
    (
        j["mode"].clone(),
        j["langkah"].as_array().unwrap().len(),
        unread.len(),
    )
}

async fn siapkan(db: &PgPool, balasan: Vec<Balasan>) -> (penagih_hak::Keadaan, Ruang, Uuid) {
    let (url, _) = palsu(balasan).await;
    let mut k = keadaan(db.clone());
    k.otak = Arc::new(otak(&url, 30_000));
    let ruang = contoh(db).await;
    let jalan = putaran::mulai(db, &ruang, JenisJalan::Periksa, "Periksa laporan ini.")
        .await
        .unwrap();
    (k, ruang, jalan)
}

fn rencana() -> Balasan {
    fungsi(
        "buat_rencana",
        json!({ "langkah": ["Cari potongan", "Periksa kasusnya", "Rangkum hasilnya"] }),
    )
}

#[sqlx::test]
async fn kuota_menit_menunggu_tanpa_langkah_lalu_menyerah(db: PgPool) {
    let (k, ruang, jalan) = siapkan(&db, vec![penuh(PER_MENIT, "7s")]).await;
    for _ in 0..5 {
        let p = satu_putaran(&k, &ruang, jalan).await;
        assert!(matches!(p[..], [Peristiwa::Tunggu(8)]), "{p:?}");
        assert_eq!(keadaan_jalan(&db, &ruang, jalan).await, (json!("ai"), 0, 8));
        lewati_tunggu(&db).await;
    }
    let p = satu_putaran(&k, &ruang, jalan).await;
    assert!(matches!(p.last(), Some(Peristiwa::Selesai)), "{p:?}");
    let (mode, _, unread) = keadaan_jalan(&db, &ruang, jalan).await;
    assert_eq!((mode, unread), (json!("aturan"), 0));
}

async fn lewati_tunggu(db: &PgPool) {
    jalankan(db, "UPDATE jalan SET tunggu_sampai = NULL").await;
}

async fn hitungan_tunggu(db: &PgPool) -> i16 {
    sqlx::query_scalar("SELECT tunggu FROM jalan")
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn kuota_harian_langsung_mode_aturan(db: PgPool) {
    let (k, ruang, jalan) = siapkan(&db, vec![penuh(PER_HARI, "7s")]).await;
    let p = satu_putaran(&k, &ruang, jalan).await;
    assert!(
        !p.iter().any(|p| matches!(p, Peristiwa::Tunggu(_))),
        "{p:?}"
    );
    assert_eq!(keadaan_jalan(&db, &ruang, jalan).await.0, "aturan");
}

#[sqlx::test]
async fn pesan_yang_kena_429_dibaca_lagi(db: PgPool) {
    let bacaan = json!({ "entri": [{ "nomor_pesanan": "SIM-1008", "jenis": "tidak_jelas",
        "nominal": null, "janji_hari_kerja": null, "kutipan": "x" }] });
    let balasan = vec![
        rencana(),
        penuh(PER_MENIT, "3s"),
        bagian(json!([{ "text": bacaan.to_string() }])),
        fungsi("lihat_petunjuk", json!({})),
        fungsi("selesai", json!({ "ringkasan": "Sudah diperiksa." })),
    ];
    let (k, ruang, jalan) = siapkan(&db, balasan).await;
    jalankan(&db, "DELETE FROM dokumen WHERE teks LIKE '%SIM-1010%'").await;
    let p = satu_putaran(&k, &ruang, jalan).await;
    assert!(
        matches!(p[..], [Peristiwa::Langkah(_), Peristiwa::Tunggu(4)]),
        "{p:?}"
    );
    // Tujuh yang jelas sudah dicatat pola kata; yang satu menunggu AI.
    assert_eq!(keadaan_jalan(&db, &ruang, jalan).await, (json!("ai"), 1, 1));
    lewati_tunggu(&db).await;
    let p = satu_putaran(&k, &ruang, jalan).await;
    assert!(matches!(p.last(), Some(Peristiwa::Selesai)), "{p:?}");
    assert_eq!(keadaan_jalan(&db, &ruang, jalan).await, (json!("ai"), 4, 0));
    let mut c = db.acquire().await.unwrap();
    let j = db::jalan::lihat(&mut c, ruang.id, jalan).await.unwrap();
    assert_eq!(j["langkah"][1]["judul"], "Membaca 7 pesan", "{j}");
    let oleh: String = sqlx::query_scalar(
        "SELECT dibaca_oleh FROM keputusan WHERE ruang_id = $1 AND nomor_pesanan = 'SIM-1008'",
    )
    .bind(ruang.id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(oleh, "ai");
}

#[sqlx::test]
async fn pembaca_hibrida_satu_panggilan_untuk_toko_contoh(db: PgPool) {
    let ruang = contoh(&db).await;
    let rekaman = Rekaman::default();
    baca_semua(&db, &ruang, &Otak::Rekaman(rekaman.clone()), None)
        .await
        .unwrap();
    // SIM-1008 tidak jelas, dan `bukan_keputusan` SIM-1010 juga dipastikan AI (R39).
    let kirim = rekaman.diterima();
    assert_eq!(kirim.len(), 2);
    let teks: String = kirim.iter().map(|k| k[0].to_string()).collect();
    assert!(
        teks.contains("SIM-1008") && teks.contains("SIM-1010"),
        "{teks}"
    );
    let banyak: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM keputusan WHERE ruang_id = $1 AND dibaca_oleh = 'aturan'",
    )
    .bind(ruang.id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(banyak, 8);
}

#[tokio::test]
async fn balasan_cacat_diulang_sekali() {
    let cacat = |alasan: &str| {
        let mut b = ok();
        b.badan["candidates"][0]["finishReason"] = json!(alasan);
        b
    };
    for rusak in [
        cacat("MAX_TOKENS"),
        cacat("MALFORMED_FUNCTION_CALL"),
        bagian(json!([])),
    ] {
        let (url, d) = palsu(vec![rusak.clone(), ok()]).await;
        let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
        assert!(hasil.is_ok(), "{hasil:?}");
        assert_eq!(d.lock().unwrap().len(), 2);

        let (url, d) = palsu(vec![rusak]).await;
        let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
        assert!(matches!(hasil, Err(GalatOtak::Jawaban(_))), "{hasil:?}");
        assert_eq!(d.lock().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn pengalihan_tidak_diikuti() {
    let (tujuan, diterima) = palsu(vec![ok()]).await;
    let lokasi = format!("{tujuan}/models/{MODEL}:generateContent");
    let app = Router::new().route(
        "/models/gemini-3.5-flash-lite:generateContent",
        post(move || async move { (StatusCode::TEMPORARY_REDIRECT, [("location", lokasi)]) }),
    );
    let pendengar = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", pendengar.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(pendengar, app).await.unwrap() });
    let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(307))), "{hasil:?}");
    assert!(diterima.lock().unwrap().is_empty());
}

#[sqlx::test]
async fn ruang_dibatasi_60_panggilan_per_24_jam(db: PgPool) {
    let (url, d) = palsu(vec![penuh(PER_MENIT, "7s"), ok()]).await;
    let o = otak(&url, 30_000);
    let r = ruang(&db).await;
    let panggil = async |r| panggil_berbayar(&db, r, &o, masukan(Tujuan::Baca)).await;
    // Yang kena 429 juga memakai kuota: tercatat, tanpa biaya.
    assert!(matches!(panggil(r).await, Err(GalatOtak::Penuh(_))));
    let baris = "SELECT count(*), sum(biaya)::bigint FROM pemakaian_ai";
    let a: (i64, i64) = sqlx::query_as(baris).fetch_one(&db).await.unwrap();
    assert_eq!(a, (1, 0));

    sqlx::query(
        "INSERT INTO pemakaian_ai
           (ruang_id, tujuan, model, token_masuk, token_cache, token_keluar, biaya, milidetik)
         SELECT $1, 'baca', 'uji', 0, 0, 0, 0, 0 FROM generate_series(1, 58)",
    )
    .bind(r)
    .execute(&db)
    .await
    .unwrap();
    assert!(panggil(r).await.is_ok(), "panggilan ke-60");
    assert!(matches!(panggil(r).await, Err(GalatOtak::AnggaranHabis)));
    assert_eq!(d.lock().unwrap().len(), 2);
    assert_eq!(buku(&db, r).await, (692_000, 0, 692_000));

    // Ruang lain tidak ikut tertahan, dan yang lebih lama dari 24 jam tidak dihitung.
    assert!(panggil(ruang(&db).await).await.is_ok());
    jalankan(
        &db,
        "UPDATE pemakaian_ai SET dibuat = now() - interval '25 hours'",
    )
    .await;
    assert!(panggil(r).await.is_ok());
}

#[sqlx::test]
async fn tunggu_ditegakkan_server(db: PgPool) {
    let (url, d) = palsu(vec![penuh(PER_MENIT, "7s"), rencana(), galat(400)]).await;
    let mut k = keadaan(db.clone());
    k.otak = Arc::new(otak(&url, 30_000));
    let ruang = contoh(&db).await;
    let jalan = putaran::mulai(&db, &ruang, JenisJalan::Periksa, "Periksa laporan ini.")
        .await
        .unwrap();
    let p = satu_putaran(&k, &ruang, jalan).await;
    assert!(matches!(p[..], [Peristiwa::Tunggu(8)]), "{p:?}");
    // Datang sebelum waktunya: tidak memanggil, tidak menambah hitungan.
    let p = satu_putaran(&k, &ruang, jalan).await;
    assert!(matches!(p[..], [Peristiwa::Tunggu(1..=8)]), "{p:?}");
    assert_eq!(d.lock().unwrap().len(), 1);
    assert_eq!(hitungan_tunggu(&db).await, 1);

    // Langkah yang berhasil mengembalikan hitungan ke nol.
    lewati_tunggu(&db).await;
    let aliran = putaran::lanjut(&k, &ruang, jalan).await.unwrap();
    let mut aliran = std::pin::pin!(aliran);
    assert!(matches!(aliran.next().await, Some(Peristiwa::Langkah(_))));
    assert_eq!(hitungan_tunggu(&db).await, 0);
}

#[sqlx::test]
async fn gambar_kena_429_dijawab_terlalu_sering(db: PgPool) {
    let (url, _) = palsu(vec![penuh(PER_MENIT, "7s")]).await;
    let mut k = keadaan(db.clone());
    k.otak = Arc::new(otak(&url, 30_000));
    let asal = [("host", "penagih.test"), ("origin", "https://penagih.test")];
    let (_, header, _) = minta_lengkap(aplikasi(k.clone()), "GET", "/api/ruang", &asal, "").await;
    let cookie = header["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let header = [
        asal[0],
        asal[1],
        ("cookie", cookie.as_str()),
        ("content-type", "multipart/form-data; boundary=BATAS"),
    ];
    let badan = "--BATAS\r\nContent-Disposition: form-data; name=\"tanggal\"\r\n\r\n\
                 2026-12-24\r\n--BATAS\r\nContent-Disposition: form-data; name=\"berkas\"; \
                 filename=\"a.webp\"\r\n\r\nRIFF0000WEBP\r\n--BATAS--\r\n";
    let app = aplikasi(k.clone());
    let (kode, _, hasil) = minta_lengkap(app, "POST", "/api/pesan/gambar", &header, badan).await;
    assert_eq!(
        (kode, &hasil["kode"]),
        (429, &json!("terlalu_sering")),
        "{hasil}"
    );
}

#[tokio::test]
async fn gambar_tanpa_teks_tidak_diulang() {
    let (url, d) = palsu(vec![bagian(json!([])), ok()]).await;
    let hasil = otak(&url, 30_000)
        .panggil(masukan(Tujuan::BacaGambar))
        .await;
    assert!(
        matches!(hasil, Err(GalatOtak::Jawaban("kosong"))),
        "{hasil:?}"
    );
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[sqlx::test]
async fn kena_429_di_percobaan_ke_12_diselesaikan_kode(db: PgPool) {
    let mut balasan = vec![rencana(), fungsi("lihat_petunjuk", json!({}))];
    balasan.extend((3..12).map(|n| {
        fungsi(
            "cari_pesan",
            json!({ "nomor": null, "kata": format!("kata {n}") }),
        )
    }));
    balasan.push(penuh(PER_MENIT, "7s"));
    let (k, ruang, jalan) = siapkan(&db, balasan).await;
    // Pembaca pesan tidak boleh ikut menghabiskan balasan penyelidik.
    baca_semua(&db, &ruang, &Otak::Mati, None).await.unwrap();
    let p = satu_putaran(&k, &ruang, jalan).await;
    assert!(matches!(p.last(), Some(Peristiwa::Selesai)), "{p:?}");
    let mut c = db.acquire().await.unwrap();
    let j = db::jalan::lihat(&mut c, ruang.id, jalan).await.unwrap();
    let langkah = j["langkah"].as_array().unwrap();
    assert!(
        langkah
            .iter()
            .any(|l| l["judul"] == "Sisanya diselesaikan tanpa AI"),
        "{j}"
    );
}
