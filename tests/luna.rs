mod bersama;

use axum::{
    Json, Router,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
};
use bersama::{RAHASIA, keadaan, minta_lengkap};
use penagih_hak::{
    agen::{
        Alat, GalatOtak, Keluaran, Masukan, Otak, Pakai, Panggilan, Tujuan,
        anggaran::panggil_berbayar, luna::Luna,
    },
    aplikasi,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

const KUNCI: &str = "sk-uji-RAHASIA-JANGAN-BOCOR";

#[derive(Clone)]
struct Balasan {
    kode: u16,
    retry_after: Option<&'static str>,
    jeda: u64,
    badan: Value,
}

fn ok() -> Balasan {
    Balasan {
        kode: 200,
        retry_after: None,
        jeda: 0,
        badan: json!({
            "status": "completed",
            "output": [
                { "type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "abc" },
                { "type": "message", "role": "assistant",
                  "content": [{ "type": "output_text", "text": "halo" }] }
            ],
            "usage": {
                "input_tokens": 1000,
                "input_tokens_details": { "cached_tokens": 400 },
                "output_tokens": 200
            }
        }),
    }
}

fn galat(kode: u16) -> Balasan {
    Balasan {
        kode,
        badan: json!({ "error": { "message": format!("kunci salah {KUNCI}"),
                                  "code": "kode_uji", "param": "param_uji" } }),
        ..ok()
    }
}

type Diterima = Arc<Mutex<Vec<(HeaderMap, Value)>>>;

/// Server pengganti OpenAI. Balasan dipakai berurutan; yang terakhir diulang.
async fn palsu(balasan: Vec<Balasan>) -> (String, Diterima) {
    let diterima: Diterima = Default::default();
    let catat = diterima.clone();
    let app = Router::new().route(
        "/responses",
        post(
            move |header: HeaderMap, Json(badan): Json<Value>| async move {
                let b = {
                    let mut catat = catat.lock().unwrap();
                    catat.push((header, badan));
                    balasan[(catat.len() - 1).min(balasan.len() - 1)].clone()
                };
                tokio::time::sleep(Duration::from_millis(b.jeda)).await;
                let mut r = (StatusCode::from_u16(b.kode).unwrap(), Json(b.badan)).into_response();
                if let Some(v) = b.retry_after {
                    r.headers_mut().insert("retry-after", v.parse().unwrap());
                }
                r
            },
        ),
    );
    let pendengar = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", pendengar.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(pendengar, app).await.unwrap() });
    (url, diterima)
}

fn otak(url: &str, lama: u64) -> Otak {
    Otak::Luna(Luna::baru(url, KUNCI, "gpt-6-luna", Duration::from_millis(lama)).unwrap())
}

const ALAT: &[Alat] = &[Alat {
    nama: "selesai",
    keterangan: "Tutup pekerjaan",
    parameter: || {
        json!({ "type": "object", "additionalProperties": false, "required": ["ringkasan"],
                "properties": { "ringkasan": { "type": "string" } } })
    },
}];

fn masukan(tujuan: Tujuan) -> Masukan {
    Masukan {
        tujuan,
        instruksi: "Baca.",
        item: vec![json!({ "role": "user", "content": "pesan" })],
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

/// Besar pesanan untuk satu `masukan`, dibaca dari panggilan yang dibiarkan habis waktu.
async fn besar_pesanan(db: &PgPool) -> i64 {
    let (url, _) = palsu(vec![Balasan { jeda: 2000, ..ok() }]).await;
    let r = ruang(db).await;
    let hasil = panggil_berbayar(db, r, &otak(&url, 100), masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::WaktuHabis)), "{hasil:?}");
    // Dua percobaan, masing-masing dianggap terpakai penuh.
    let besar = buku(db, r).await.2 / 2;
    jalankan(db, "UPDATE anggaran_ai SET terpakai = 0").await;
    jalankan(db, "DELETE FROM pemakaian_ai").await;
    besar
}

#[tokio::test]
async fn badan_permintaan_benar() {
    let (url, diterima) = palsu(vec![ok()]).await;
    let o = otak(&url, 5000);
    let skema = json!({ "type": "object", "additionalProperties": false, "required": [], "properties": {} });
    let k = o
        .panggil(Masukan {
            skema: Some(skema.clone()),
            ..masukan(Tujuan::Baca)
        })
        .await
        .unwrap();
    assert_eq!(k.teks.as_deref(), Some("halo"));
    assert_eq!(k.item, ok().badan["output"].as_array().unwrap().clone());
    assert!(k.panggilan.is_none());
    assert_eq!(
        k.pakai,
        Pakai {
            masuk: 1000,
            cache: 400,
            tulis_cache: 0,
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
    assert_eq!(d[0].0["authorization"], format!("Bearer {KUNCI}"));
    for (_, b) in d.iter() {
        assert_eq!(b["model"], "gpt-6-luna");
        assert_eq!(b["store"], false);
        assert_eq!(b["parallel_tool_calls"], false);
        assert_eq!(b["include"], json!(["reasoning.encrypted_content"]));
        assert_eq!(b["instructions"], "Baca.");
        assert_eq!(b["input"], json!([{ "role": "user", "content": "pesan" }]));
    }
    let harapan = [("low", 1500), ("medium", 2500), ("low", 2000)];
    for ((_, b), (effort, maks)) in d.iter().zip(harapan) {
        assert_eq!(b["reasoning"]["effort"], effort);
        assert_eq!(b["max_output_tokens"], maks);
    }
    assert!(d[0].1.get("tools").is_none());
    assert_eq!(
        d[0].1["text"]["format"],
        json!({ "type": "json_schema", "name": "baca", "strict": true, "schema": skema })
    );
    assert!(d[1].1.get("text").is_none());
    let alat = &d[1].1["tools"][0];
    assert_eq!(alat["type"], "function");
    assert_eq!(alat["name"], "selesai");
    assert_eq!(alat["strict"], true);
    assert_eq!(alat["parameters"]["additionalProperties"], false);
}

#[tokio::test]
async fn panggilan_alat_dibaca() {
    let mut b = ok();
    b.badan["output"] = json!([{ "type": "function_call", "id": "fc_1", "call_id": "call_1",
                                 "name": "selesai", "arguments": "{\"ringkasan\":\"x\"}" }]);
    let (url, _) = palsu(vec![b]).await;
    let k = otak(&url, 5000)
        .panggil(masukan(Tujuan::Selidik))
        .await
        .unwrap();
    let p = k.panggilan.unwrap();
    assert_eq!(
        (p.call_id.as_str(), p.nama.as_str(), p.argumen.as_str()),
        ("call_1", "selesai", "{\"ringkasan\":\"x\"}")
    );
}

#[tokio::test]
async fn coba_ulang_sekali_untuk_429_dan_500() {
    for kode in [429, 500] {
        let (url, d) = palsu(vec![galat(kode), ok()]).await;
        assert!(
            otak(&url, 5000)
                .panggil(masukan(Tujuan::Baca))
                .await
                .is_ok()
        );
        assert_eq!(d.lock().unwrap().len(), 2);

        let (url, d) = palsu(vec![galat(kode)]).await;
        let hasil = otak(&url, 5000).panggil(masukan(Tujuan::Baca)).await;
        assert!(
            matches!(hasil, Err(GalatOtak::Http(k)) if k == kode),
            "{hasil:?}"
        );
        assert_eq!(d.lock().unwrap().len(), 2);
    }

    // Retry-After ditunggu bila muat di batas waktu, dan tidak mengulang bila tidak muat.
    let tunggu = Balasan {
        retry_after: Some("1"),
        ..galat(429)
    };
    let (url, d) = palsu(vec![tunggu.clone(), ok()]).await;
    let mulai = Instant::now();
    assert!(
        otak(&url, 5000)
            .panggil(masukan(Tujuan::Baca))
            .await
            .is_ok()
    );
    assert!(mulai.elapsed() >= Duration::from_secs(1));
    assert_eq!(d.lock().unwrap().len(), 2);

    let (url, d) = palsu(vec![tunggu, ok()]).await;
    let hasil = otak(&url, 500).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(429))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn retry_after_lebih_dari_5_detik_tidak_ditunggu() {
    let lama = Balasan {
        retry_after: Some("20"),
        ..galat(429)
    };
    let (url, d) = palsu(vec![lama, ok()]).await;
    let mulai = Instant::now();
    let hasil = otak(&url, 30_000).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(429))), "{hasil:?}");
    assert!(mulai.elapsed() < Duration::from_secs(2));
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn masukan_terlalu_panjang_tidak_dikirim() {
    let (url, d) = palsu(vec![ok()]).await;
    let o = otak(&url, 10_000);
    let besar = "a".repeat(3 * 272_000);
    let mut m = masukan(Tujuan::Baca);
    m.item = vec![json!({ "role": "user", "content": besar })];
    let hasil = o.panggil(m).await;
    assert!(matches!(hasil, Err(GalatOtak::Jawaban(_))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 0);

    // Base64 gambar bukan ukuran tokennya (R32).
    let mut m = masukan(Tujuan::BacaGambar);
    m.item = vec![json!({ "role": "user", "content": [
        { "type": "input_image", "image_url": format!("data:image/png;base64,{besar}") }
    ] })];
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
    let hasil = otak(&url, 5000).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Http(400))), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn waktu_habis_30_detik() {
    // Nilai produksi 30 detik (TRD 2); di sini dipendekkan.
    assert_eq!(
        penagih_hak::agen::luna::BATAS_WAKTU,
        Duration::from_secs(30)
    );
    let (url, d) = palsu(vec![Balasan { jeda: 3000, ..ok() }]).await;
    let mulai = Instant::now();
    let hasil = otak(&url, 200).panggil(masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::WaktuHabis)), "{hasil:?}");
    assert!(mulai.elapsed() < Duration::from_secs(2));
    assert_eq!(d.lock().unwrap().len(), 2);
}

#[sqlx::test]
async fn biaya_dihitung_nanodolar(db: PgPool) {
    let pakai = Pakai {
        masuk: 1000,
        cache: 400,
        tulis_cache: 0,
        keluar: 200,
    };
    assert_eq!(pakai.biaya(), 164_000);
    // Token tulis cache termasuk token masuk, ditagih 125 alih-alih 100.
    assert_eq!(
        Pakai {
            tulis_cache: 100,
            ..pakai
        }
        .biaya(),
        166_500
    );

    let (url, _) = palsu(vec![ok()]).await;
    let r = ruang(&db).await;
    panggil_berbayar(&db, r, &otak(&url, 5000), masukan(Tujuan::Baca))
        .await
        .unwrap();
    assert_eq!(buku(&db, r).await, (164_000, 0, 164_000));
    let baris: (Uuid, String, String, i32, i32, i32, i64) = sqlx::query_as(
        "SELECT ruang_id, tujuan, model, token_masuk, token_cache, token_keluar, biaya
         FROM pemakaian_ai",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        baris,
        (
            r,
            "baca".into(),
            "gpt-6-luna".into(),
            1000,
            400,
            200,
            164_000
        )
    );
}

#[sqlx::test]
async fn jawaban_terpotong_tetap_ditagih(db: PgPool) {
    let mut b = ok();
    b.badan["status"] = json!("incomplete");
    let (url, d) = palsu(vec![b]).await;
    let r = ruang(&db).await;
    let hasil = panggil_berbayar(&db, r, &otak(&url, 5000), masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::Jawaban(_))), "{hasil:?}");
    assert_eq!(buku(&db, r).await, (164_000, 0, 164_000));
    assert_eq!(d.lock().unwrap().len(), 1);
}

#[sqlx::test]
async fn ditolak_tidak_ditagih_habis_waktu_ditagih_penuh(db: PgPool) {
    let (url, _) = palsu(vec![galat(400)]).await;
    let r = ruang(&db).await;
    let _ = panggil_berbayar(&db, r, &otak(&url, 5000), masukan(Tujuan::Baca)).await;
    assert_eq!(buku(&db, r).await, (0, 0, 0));
    // Tidak ada yang mendengarkan: permintaan tidak pernah sampai.
    let _ = panggil_berbayar(
        &db,
        r,
        &otak("http://127.0.0.1:1", 5000),
        masukan(Tujuan::Baca),
    )
    .await;
    assert_eq!(buku(&db, r).await, (0, 0, 0));

    let besar = besar_pesanan(&db).await;
    // Teks masukan uji kecil, jadi pesanan didominasi 1500 token keluar x 500.
    assert!((750_000..800_000).contains(&besar), "{besar}");
}

#[sqlx::test]
async fn dibatalkan_tetap_dibukukan(db: PgPool) {
    let (url, _) = palsu(vec![Balasan { jeda: 500, ..ok() }]).await;
    let r = ruang(&db).await;
    let o = otak(&url, 5000);
    let potong = tokio::time::timeout(
        Duration::from_millis(200),
        panggil_berbayar(&db, r, &o, masukan(Tujuan::Baca)),
    )
    .await;
    assert!(potong.is_err());
    assert!(buku(&db, r).await.1 > 0);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(buku(&db, r).await, (164_000, 0, 164_000));
}

#[sqlx::test]
async fn anggaran_habis_tidak_memanggil(db: PgPool) {
    jalankan(&db, "UPDATE anggaran_ai SET batas = 1").await;
    let (url, d) = palsu(vec![ok()]).await;
    let r = ruang(&db).await;
    let hasil = panggil_berbayar(&db, r, &otak(&url, 5000), masukan(Tujuan::Baca)).await;
    assert!(matches!(hasil, Err(GalatOtak::AnggaranHabis)), "{hasil:?}");
    assert_eq!(d.lock().unwrap().len(), 0);
    assert_eq!(buku(&db, r).await, (0, 0, 0));
}

async fn dua_puluh(db: &PgPool, ruang: Uuid, url: &str) -> usize {
    let o = otak(url, 10_000);
    let semua: Vec<_> = (0..20)
        .map(|_| {
            let (db, o) = (db.clone(), o.clone());
            tokio::spawn(
                async move { panggil_berbayar(&db, ruang, &o, masukan(Tujuan::Baca)).await },
            )
        })
        .collect();
    let mut berhasil = 0;
    for t in semua {
        match t.await.unwrap() {
            Ok(_) => berhasil += 1,
            Err(GalatOtak::AnggaranHabis) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
    berhasil
}

#[sqlx::test]
async fn dua_puluh_panggilan_bersamaan_tidak_melewati_batas(db: PgPool) {
    let besar = besar_pesanan(&db).await;
    sqlx::query("UPDATE anggaran_ai SET batas = $1")
        .bind(3 * besar)
        .execute(&db)
        .await
        .unwrap();
    let (url, d) = palsu(vec![Balasan { jeda: 2000, ..ok() }]).await;
    let r = ruang(&db).await;
    assert_eq!(dua_puluh(&db, r, &url).await, 3);
    assert_eq!(d.lock().unwrap().len(), 3);
    assert_eq!(buku(&db, r).await, (3 * 164_000, 0, 3 * 164_000));
}

#[sqlx::test]
async fn batas_ruang_100_juta_nanodolar(db: PgPool) {
    let besar = besar_pesanan(&db).await;
    let r = ruang(&db).await;
    sqlx::query("UPDATE ruang SET ai_nusd = 100000000 - $1 WHERE id = $2")
        .bind(2 * besar)
        .bind(r)
        .execute(&db)
        .await
        .unwrap();
    let (url, d) = palsu(vec![Balasan { jeda: 2000, ..ok() }]).await;
    assert_eq!(dua_puluh(&db, r, &url).await, 2);
    assert_eq!(d.lock().unwrap().len(), 2);
    let (terpakai, dipesan, ruang_nusd) = buku(&db, r).await;
    assert_eq!((terpakai, dipesan), (2 * 164_000, 0));
    assert!(ruang_nusd <= 100_000_000);
    // Ruang lain tidak ikut tertahan.
    let lain = ruang(&db).await;
    assert!(
        panggil_berbayar(&db, lain, &otak(&url, 5000), masukan(Tujuan::Baca))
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
    let (url, _) = palsu(vec![Balasan { jeda: 1000, ..ok() }]).await;
    let r = ruang(&db).await;
    let o = otak(&url, 5000);
    let (hasil, sisa) = tokio::join!(panggil_berbayar(&db, r, &o, masukan(Tujuan::Baca)), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        bersih().await;
        buku(&db, r).await.1
    });
    hasil.unwrap();
    assert!(sisa > 0);
    assert_eq!(buku(&db, r).await, (700 + 164_000, 0, 164_000));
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
        for ada in ["kode_uji", "param_uji", "max_output_tokens"] {
            assert!(log.contains(ada), "{ada}: {log}");
        }
        assert!(!log.contains("pesan-penjual-pribadi"), "{log}");
        return;
    }
    let mut m = masukan(Tujuan::Baca);
    m.item = vec![json!({ "role": "user", "content": "pesan-penjual-pribadi" })];
    let (url, _) = palsu(vec![galat(401)]).await;
    let o = otak(&url, 5000);
    let galat_balik = o.panggil(m.clone()).await.unwrap_err();
    assert!(!format!("{galat_balik:?}").contains("BOCOR"));
    assert!(!format!("{o:?}").contains("BOCOR"));
    let mut terpotong = ok();
    terpotong.badan["status"] = json!("incomplete");
    terpotong.badan["incomplete_details"] = json!({ "reason": "max_output_tokens" });
    let (url_potong, _) = palsu(vec![terpotong]).await;
    assert!(otak(&url_potong, 5000).panggil(m.clone()).await.is_err());
    // Kunci yang tidak bisa jadi header: galat reqwest tidak boleh mengutipnya.
    let rusak =
        Otak::Luna(Luna::baru(&url, "sk-BOCOR\n", "gpt-6-luna", Duration::from_secs(1)).unwrap());
    assert!(!format!("{:?}", rusak.panggil(m).await.unwrap_err()).contains("BOCOR"));
}

/// `cargo test --test luna -- --ignored panggilan_sungguhan --nocapture` (kunci dari `.env`).
#[tokio::test]
#[ignore = "memanggil OpenAI sungguhan dan berbiaya"]
async fn panggilan_sungguhan() {
    dotenvy::dotenv().ok();
    let kunci = std::env::var("OPENAI_API_KEY").unwrap_or_default();
    let kunci = kunci.trim();
    assert!(
        !kunci.is_empty(),
        "OPENAI_API_KEY kosong: isi di .env, tidak ada yang diuji"
    );
    let model = std::env::var("MODEL_AI")
        .ok()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "gpt-6-luna".into());
    let o = Otak::Luna(
        Luna::baru(
            "https://api.openai.com/v1",
            kunci,
            &model,
            Duration::from_secs(30),
        )
        .unwrap(),
    );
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

    let skema = json!({ "type": "object", "additionalProperties": false, "required": ["jawab"],
                        "properties": { "jawab": { "type": "string" } } });
    let k = panggil(
        "skema",
        Masukan {
            skema: Some(skema),
            ..masukan(Tujuan::Baca)
        },
    )
    .await;
    assert!(k.teks.is_some());

    // Bentuk paling berisiko: alat strict, lalu item keluaran dikirim ulang apa adanya.
    let mut m = Masukan {
        instruksi: "Panggil alat selesai dengan ringkasan satu kata. Setelah hasilnya datang, jawab satu kata.",
        alat: ALAT,
        ..masukan(Tujuan::Selidik)
    };
    let k = panggil("alat 1", m.clone()).await;
    let call_id = k.panggilan.expect("alat tidak dipanggil").call_id;
    m.item.extend(k.item);
    m.item
        .push(json!({ "type": "function_call_output", "call_id": call_id, "output": "{}" }));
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
        "CREATE TRIGGER gagal BEFORE INSERT ON pemakaian_ai FOR EACH ROW EXECUTE FUNCTION gagal()",
    ] {
        jalankan(&db, sql).await;
    }
    panggil_berbayar(&db, r, &otak(&url, 5000), masukan(Tujuan::Baca))
        .await
        .unwrap();
    let (terpakai, dipesan, ruang) = buku(&db, r).await;
    assert!(terpakai > 0 && terpakai == ruang);
    assert_eq!(dipesan, 0);
}
