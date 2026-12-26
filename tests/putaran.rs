mod bersama;

use bersama::{keadaan, minta_lengkap};
use futures_util::{Stream, StreamExt};
use penagih_hak::{
    Keadaan,
    agen::{
        GalatOtak, Keluaran, Masukan, Otak, Pakai, Panggilan, Rekaman, Tujuan,
        alat::{self, DAFTAR},
        anggaran::panggil_berbayar,
        baca::baca_semua,
        putaran::{self, JenisJalan, Peristiwa},
    },
    aplikasi, db,
    galat::Galat,
    kasus,
    rute::ruang::{Mode, Ruang},
    simulasi,
    surat::{self, Penulis},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

async fn contoh(db: &PgPool) -> Ruang {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO ruang (sidik_token) VALUES (sha256(gen_random_uuid()::text::bytea)) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let mut tx = db.begin().await.unwrap();
    simulasi::isi_toko_contoh(&mut tx, id).await.unwrap();
    tx.commit().await.unwrap();
    Ruang {
        id,
        mode: Mode::Contoh,
        hari_ini: simulasi::HARI_INI,
    }
}

/// Pesan dibaca lebih dulu dan kasusnya dibuat, supaya id-nya bisa ditulis di rekaman.
async fn contoh_terbaca(db: &PgPool) -> Ruang {
    let ruang = contoh(db).await;
    baca_semua(db, &ruang, &Otak::Mati, None).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &ruang).await.unwrap();
    tx.commit().await.unwrap();
    ruang
}

fn panggil(n: usize, nama: &str, argumen: Value) -> Keluaran {
    let call_id = format!("call_{n}");
    Keluaran {
        item: vec![json!({ "role": "model", "parts": [{
            "functionCall": { "id": call_id, "name": nama, "args": argumen },
            "thoughtSignature": format!("tanda-{n}") }] })],
        teks: None,
        panggilan: Some(Panggilan {
            call_id,
            nama: nama.into(),
            argumen: argumen.to_string(),
        }),
        pakai: Pakai::default(),
    }
}

fn rencana(n: usize) -> Keluaran {
    let isi = json!({ "langkah": ["Cari potongan", "Periksa kasusnya", "Rangkum hasilnya"] });
    panggil(n, "buat_rencana", isi)
}

fn tutup(n: usize) -> Keluaran {
    let isi = json!({ "ringkasan": "Semua kasus sudah diperiksa." });
    panggil(n, "selesai", isi)
}

fn dengan(db: &PgPool, balasan: Vec<Keluaran>) -> (Keadaan, Rekaman) {
    let rekaman = Rekaman::new(balasan);
    let mut k = keadaan(db.clone());
    k.otak = Arc::new(Otak::Rekaman(rekaman.clone()));
    (k, rekaman)
}

async fn mulai(db: &PgPool, ruang: &Ruang) -> Uuid {
    putaran::mulai(db, ruang, JenisJalan::Periksa, "Periksa laporan ini.")
        .await
        .unwrap()
}

async fn habiskan(aliran: impl Stream<Item = Peristiwa>) -> Vec<Peristiwa> {
    let semua = aliran.collect::<Vec<_>>();
    tokio::time::timeout(Duration::from_secs(20), semua)
        .await
        .expect("aliran tidak selesai")
}

async fn jalankan(k: &Keadaan, ruang: &Ruang, jalan: Uuid) -> Vec<Peristiwa> {
    habiskan(putaran::lanjut(k, ruang, jalan).await.unwrap()).await
}

async fn lihat(db: &PgPool, ruang: &Ruang, jalan: Uuid) -> Value {
    let mut c = db.acquire().await.unwrap();
    db::jalan::lihat(&mut c, ruang.id, jalan).await.unwrap()
}

/// Nama alat tiap langkah; "-" untuk langkah buatan kode. Nomornya harus 1..n.
fn alat_langkah(j: &Value) -> Vec<String> {
    let langkah = j["langkah"].as_array().unwrap();
    for (i, l) in langkah.iter().enumerate() {
        assert_eq!(l["nomor"], i + 1, "{j}");
    }
    langkah
        .iter()
        .map(|l| l["alat"].as_str().unwrap_or("-").to_string())
        .collect()
}

async fn angka(db: &PgPool, sql: &'static str, ruang: &Ruang) -> i64 {
    sqlx::query_scalar(sql)
        .bind(ruang.id)
        .fetch_one(db)
        .await
        .unwrap()
}

const SIAP: &str = "SELECT coalesce(sum(nominal), 0)::bigint FROM kasus
                    WHERE ruang_id = $1 AND status = 'siap'";

async fn id_kasus(db: &PgPool, ruang: &Ruang, nomor: &str) -> String {
    let id: Uuid = sqlx::query_scalar(
        "SELECT k.id FROM kasus k JOIN pesanan p ON p.id = k.pesanan_id
         WHERE k.ruang_id = $1 AND p.nomor = $2",
    )
    .bind(ruang.id)
    .bind(nomor)
    .fetch_one(db)
    .await
    .unwrap();
    id.to_string()
}

async fn id_keputusan(db: &PgPool, ruang: &Ruang, nomor: &str) -> String {
    let id: Uuid = sqlx::query_scalar(
        "SELECT id FROM keputusan WHERE ruang_id = $1 AND nomor_pesanan = $2 AND aktif
         ORDER BY tanggal DESC LIMIT 1",
    )
    .bind(ruang.id)
    .bind(nomor)
    .fetch_one(db)
    .await
    .unwrap();
    id.to_string()
}

async fn status(db: &PgPool, id: &str) -> String {
    sqlx::query_scalar("SELECT status FROM kasus WHERE id = $1::uuid")
        .bind(id)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn alat_langsung(db: &PgPool, ruang: &Ruang, nama: &str, argumen: Value) -> Value {
    let mut tx = db.begin().await.unwrap();
    let h = alat::jalankan(&mut tx, ruang, Uuid::nil(), nama, &argumen.to_string())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    h.hasil
}

#[sqlx::test]
async fn periksa_toko_contoh(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    assert_eq!(angka(&db, SIAP, &ruang).await, 6_059_500);
    let k1008 = id_kasus(&db, &ruang, "SIM-1008").await;
    let tafsir = json!({ "keputusan_id": id_keputusan(&db, &ruang, "SIM-1008").await,
                         "jenis": "banding_disetujui", "alasan": "Berpihak kepada toko." });
    let surat = json!({ "daftar": [{ "kasus_id": k1008, "narasi": "Mohon dikembalikan." }] });
    let (k, _) = dengan(
        &db,
        vec![
            rencana(1),
            panggil(2, "lihat_petunjuk", json!({})),
            panggil(3, "periksa_kasus", json!({ "kasus_ids": [k1008] })),
            panggil(4, "lihat_pesanan", json!({ "nomor": "SIM-1008" })),
            panggil(
                5,
                "cari_pesan",
                json!({ "nomor": "SIM-1008", "kata": null }),
            ),
            panggil(6, "cek_aturan", json!({ "jenis": "banding_menang" })),
            panggil(7, "tafsirkan_pesan", tafsir),
            panggil(8, "periksa_kasus", json!({ "kasus_ids": [k1008] })),
            panggil(
                9,
                "minta_bukti",
                json!({ "daftar": [{ "kasus_id": id_kasus(&db, &ruang, "SIM-1007").await,
                        "pertanyaan": "Ada foto paketnya di atas timbangan?" }] }),
            ),
            panggil(10, "susun_surat", surat),
            panggil(11, "kirim_surat", json!({ "kasus_id": k1008 })),
            tutup(12),
        ],
    );
    let jalan = mulai(&db, &ruang).await;
    let peristiwa = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(peristiwa.last(), Some(Peristiwa::Selesai)));
    assert_eq!(peristiwa.len(), 13);

    let j = lihat(&db, &ruang, jalan).await;
    assert_eq!(j["status"], "selesai");
    assert_eq!(j["mode"], "ai");
    assert_eq!(j["rencana"].as_array().unwrap().len(), 3);
    let nama = alat_langkah(&j);
    assert_eq!(nama.len(), 12);
    assert_eq!(nama[0], "buat_rencana");
    for (i, l) in j["langkah"].as_array().unwrap().iter().enumerate() {
        assert!(l.get("item").is_none());
        let kunci: Vec<&String> = l["hasil"].as_object().unwrap().keys().collect();
        assert_eq!(kunci, ["teks"], "{i} {l}");
    }
    let galat: Vec<(i32, String)> = sqlx::query_as(
        "SELECT nomor::int, hasil->>'galat' FROM langkah
         WHERE ruang_id = $1 AND hasil ? 'galat' ORDER BY nomor",
    )
    .bind(ruang.id)
    .fetch_all(&db)
    .await
    .unwrap();
    // Surat tersusun, tetapi tanpa persetujuan penjual tidak terkirim.
    assert_eq!(galat, [(11, "menunggu_persetujuan".to_string())]);
    let surat = "SELECT count(*) FROM surat WHERE ruang_id = $1";
    assert_eq!(angka(&db, surat, &ruang).await, 1);
    assert_eq!(angka(&db, SIAP, &ruang).await, 6_088_000);
    assert_eq!(status(&db, &k1008).await, "siap");
    let ai = "SELECT count(*) FROM keputusan
              WHERE ruang_id = $1 AND aktif AND dibaca_oleh = 'ai' AND jenis = 'banding_disetujui'";
    assert_eq!(angka(&db, ai, &ruang).await, 1);
    let catatan = "SELECT count(*) FROM kasus WHERE ruang_id = $1 AND catatan LIKE 'Ada foto%'";
    assert_eq!(angka(&db, catatan, &ruang).await, 1);
}

#[sqlx::test]
async fn putus_lalu_lanjut_tanpa_ganda(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let mut balasan = vec![rencana(1), panggil(2, "lihat_petunjuk", json!({}))];
    for (n, jenis) in [
        "banding_menang",
        "pesanan_gagal",
        "klaim_belum_cair",
        "pph_agustus",
        "selisih_ongkir",
    ]
    .into_iter()
    .enumerate()
    {
        balasan.push(panggil(n + 3, "cek_aturan", json!({ "jenis": jenis })));
    }
    balasan.push(tutup(8));
    let (k, rekaman) = dengan(&db, balasan);
    let jalan = mulai(&db, &ruang).await;

    let mut aliran = Box::pin(putaran::lanjut(&k, &ruang, jalan).await.unwrap());
    for _ in 0..4 {
        assert!(matches!(aliran.next().await, Some(Peristiwa::Langkah(_))));
    }
    drop(aliran);
    let bebas = "SELECT count(*) FROM jalan WHERE ruang_id = $1 AND dikunci_sampai IS NULL";
    for _ in 0..200 {
        if angka(&db, bebas, &ruang).await == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let sebelum = alat_langkah(&lihat(&db, &ruang, jalan).await).len();
    assert!((4..8).contains(&sebelum), "{sebelum}");

    let peristiwa = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(peristiwa.last(), Some(Peristiwa::Selesai)));
    let j = lihat(&db, &ruang, jalan).await;
    let nama = alat_langkah(&j);
    assert_eq!(nama.len(), 8);
    assert_eq!(nama.iter().filter(|n| *n == "cek_aturan").count(), 5);
    assert_eq!(rekaman.diterima().len(), 8);

    // Menyambung lagi setelah selesai tidak mengerjakan apa pun.
    let lagi = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(lagi[..], [Peristiwa::Selesai]));
}

#[sqlx::test]
async fn proses_mati_di_tengah_langkah(db: PgPool) {
    let ruang = contoh(&db).await;
    // Langkahnya gagal disimpan setelah alat mengubah data.
    for sql in [
        "CREATE FUNCTION mati() RETURNS trigger LANGUAGE plpgsql AS
         $$ BEGIN IF NEW.alat = 'lihat_petunjuk' THEN RAISE 'mati'; END IF; RETURN NEW; END $$",
        "CREATE TRIGGER mati BEFORE INSERT ON langkah FOR EACH ROW EXECUTE FUNCTION mati()",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
    }
    let k = keadaan(db.clone());
    let jalan = mulai(&db, &ruang).await;
    let peristiwa = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(peristiwa.last(), Some(Peristiwa::Galat(_))));
    let kasus = "SELECT count(*) FROM kasus WHERE ruang_id = $1";
    assert_eq!(angka(&db, kasus, &ruang).await, 0);
    assert_eq!(alat_langkah(&lihat(&db, &ruang, jalan).await).len(), 2);

    sqlx::query("DROP TRIGGER mati ON langkah")
        .execute(&db)
        .await
        .unwrap();
    let peristiwa = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(peristiwa.last(), Some(Peristiwa::Selesai)));
    assert_eq!(angka(&db, kasus, &ruang).await, 13);
}

async fn http_ruang(db: &PgPool, k: &Keadaan) -> (Ruang, String) {
    let app = aplikasi(k.clone());
    let (_, header, _) = minta_lengkap(app, "GET", "/api/ruang", &[], "").await;
    let cookie = header["set-cookie"].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_string();
    let id: Uuid = sqlx::query_scalar("SELECT id FROM ruang")
        .fetch_one(db)
        .await
        .unwrap();
    let mut tx = db.begin().await.unwrap();
    simulasi::isi_toko_contoh(&mut tx, id).await.unwrap();
    tx.commit().await.unwrap();
    let ruang = Ruang {
        id,
        mode: Mode::Contoh,
        hari_ini: simulasi::HARI_INI,
    };
    (ruang, cookie)
}

async fn kirim(k: &Keadaan, cookie: &str, metode: &str, rute: &str, badan: &str) -> (u16, Value) {
    let header = [
        ("host", "penagih.test"),
        ("origin", "https://penagih.test"),
        ("cookie", cookie),
    ];
    let app = aplikasi(k.clone());
    let (kode, _, badan) = minta_lengkap(app, metode, rute, &header, badan).await;
    (kode, badan)
}

#[sqlx::test]
async fn dua_tab_satu_agen(db: PgPool) {
    let k = keadaan(db.clone());
    let (ruang, cookie) = http_ruang(&db, &k).await;
    let (kode, badan) = kirim(&k, &cookie, "POST", "/api/jalan", "").await;
    assert_eq!(kode, 200, "{badan}");
    let id = badan["id"].as_str().unwrap().to_string();
    let jalan: Uuid = id.parse().unwrap();

    // Belum dibaca, jadi tab pertama berhenti di tengah dengan giliran di tangannya.
    let pertama = putaran::lanjut(&k, &ruang, jalan).await.unwrap();
    let lanjut = format!("/api/jalan/{id}/lanjut");
    for rute in [lanjut.as_str(), "/api/jalan"] {
        let (kode, badan) = kirim(&k, &cookie, "POST", rute, "").await;
        assert_eq!((kode, &badan["kode"]), (409, &json!("agen_sedang_jalan")));
    }
    habiskan(pertama).await;

    let (kode, j) = kirim(&k, &cookie, "GET", &format!("/api/jalan/{id}"), "").await;
    assert_eq!(kode, 200);
    assert_eq!(j["status"], "selesai");
    assert_eq!(j["mode"], "aturan");
    let (_, r) = kirim(&k, &cookie, "GET", "/api/ruang", "").await;
    assert_eq!(r["jalan"]["id"], id);
    assert_eq!(r["jalan"]["status"], "selesai");

    // Ruang lain tidak melihat jalan ini.
    let (_, header, _) = minta_lengkap(aplikasi(k.clone()), "GET", "/api/ruang", &[], "").await;
    let lain = header["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    for (metode, rute) in [("GET", format!("/api/jalan/{id}")), ("POST", lanjut)] {
        assert_eq!(kirim(&k, lain, metode, &rute, "").await.0, 404);
    }
}

#[sqlx::test]
async fn aliran_sse(db: PgPool) {
    let k = keadaan(db.clone());
    let (_, cookie) = http_ruang(&db, &k).await;
    let (_, badan) = kirim(&k, &cookie, "POST", "/api/jalan", "{}").await;
    let rute = format!("/api/jalan/{}/lanjut", badan["id"].as_str().unwrap());
    let permintaan = axum::http::Request::post(rute)
        .header("host", "penagih.test")
        .header("origin", "https://penagih.test")
        .header("cookie", &cookie)
        .body(axum::body::Body::empty())
        .unwrap();
    let balasan = tower::ServiceExt::oneshot(aplikasi(k), permintaan)
        .await
        .unwrap();
    assert_eq!(balasan.headers()["content-type"], "text/event-stream");
    let isi = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    let isi = String::from_utf8(isi.to_vec()).unwrap();
    assert!(isi.starts_with("event: langkah\ndata: {"), "{isi}");
    assert!(isi.contains("Membaca 8 pesan"), "{isi}");
    assert!(isi.ends_with("event: selesai\ndata: {}\n\n"), "{isi}");
}

#[sqlx::test]
async fn langkah_ke_31_ditutup(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let (k, rekaman) = dengan(&db, vec![]);
    let jalan = mulai(&db, &ruang).await;
    sqlx::query(
        "INSERT INTO langkah (ruang_id, jalan_id, nomor, judul, hasil, item)
         SELECT $1, $2, n, 'x', '{}', '[]' FROM generate_series(1, 30) n",
    )
    .bind(ruang.id)
    .bind(jalan)
    .execute(&db)
    .await
    .unwrap();
    jalankan(&k, &ruang, jalan).await;
    let j = lihat(&db, &ruang, jalan).await;
    let nama = alat_langkah(&j);
    assert_eq!(nama.len(), 31);
    assert_eq!(nama[30], "selesai");
    assert_eq!(j["status"], "selesai");
    let teks = j["langkah"][30]["hasil"]["teks"].as_str().unwrap();
    assert!(
        teks.starts_with("Pemeriksaan dihentikan di batas langkah."),
        "{teks}"
    );
    assert!(teks.contains("siap ditagih"), "{teks}");
    assert!(rekaman.diterima().is_empty());
}

#[sqlx::test]
async fn galat_sama_tiga_kali_pindah_mode(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let salah = |n| panggil(n, "lihat_pesanan", json!({ "nomor": "SIM-9999" }));
    let (k, rekaman) = dengan(
        &db,
        vec![rencana(1), salah(2), salah(3), salah(4), salah(5)],
    );
    let jalan = mulai(&db, &ruang).await;
    let peristiwa = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(peristiwa.last(), Some(Peristiwa::Selesai)));
    assert_eq!(rekaman.diterima().len(), 4);
    let j = lihat(&db, &ruang, jalan).await;
    assert_eq!(j["mode"], "aturan");
    assert_eq!(
        alat_langkah(&j),
        [
            "buat_rencana",
            "lihat_pesanan",
            "lihat_pesanan",
            "lihat_pesanan",
            "-",
            "buat_rencana",
            "lihat_petunjuk",
            "periksa_kasus",
            "susun_surat",
            "selesai"
        ]
    );
}

#[sqlx::test]
async fn anggaran_habis_di_tengah(db: PgPool) {
    let ruang = contoh(&db).await;
    let mut mahal = rencana(1);
    mahal.pakai = Pakai {
        keluar: 1_000_000,
        ..Pakai::default()
    };
    let (k, rekaman) = dengan(&db, vec![mahal]);
    let jalan = mulai(&db, &ruang).await;
    let peristiwa = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(peristiwa.last(), Some(Peristiwa::Selesai)));
    assert_eq!(rekaman.diterima().len(), 1);
    let j = lihat(&db, &ruang, jalan).await;
    assert_eq!(j["mode"], "aturan");
    assert_eq!(j["status"], "selesai");
    assert_eq!(
        alat_langkah(&j),
        [
            "buat_rencana",
            "-",
            "-",
            "buat_rencana",
            "lihat_petunjuk",
            "periksa_kasus",
            "susun_surat",
            "selesai"
        ]
    );
    assert_eq!(j["langkah"][1]["judul"], "Membaca 8 pesan");
    assert_eq!(j["langkah"][2]["judul"], "Beralih ke Mode tanpa AI");
    assert_eq!(angka(&db, SIAP, &ruang).await, 6_059_500);
}

#[sqlx::test]
async fn agen_tidak_bisa_mengubah_putusan(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let k1005 = id_kasus(&db, &ruang, "SIM-1005").await;
    let sebelum = status(&db, &k1005).await;
    let tafsir =
        |id: &str, jenis: &str| json!({ "keputusan_id": id, "jenis": jenis, "alasan": "x" });
    let jelas = id_keputusan(&db, &ruang, "SIM-1005").await;
    let h = alat_langsung(
        &db,
        &ruang,
        "tafsirkan_pesan",
        tafsir(&jelas, "banding_disetujui"),
    )
    .await;
    assert_eq!(h["galat"], "bukan_tidak_jelas");
    assert_eq!(status(&db, &k1005).await, sebelum);

    // Koreksi penjual, juga "tidak_jelas", tidak boleh ditimpa.
    let id: Uuid = id_keputusan(&db, &ruang, "SIM-1008").await.parse().unwrap();
    let mut tx = db.begin().await.unwrap();
    db::pesan::koreksi(&mut tx, ruang.id, id, "tidak_jelas", None, None)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let milik = id_keputusan(&db, &ruang, "SIM-1008").await;
    let h = alat_langsung(
        &db,
        &ruang,
        "tafsirkan_pesan",
        tafsir(&milik, "banding_disetujui"),
    )
    .await;
    assert_eq!(h["galat"], "bukan_tidak_jelas");

    // Arti yang melawan kutipannya ditolak pemeriksa.
    let ruang = contoh_terbaca(&db).await;
    let id = id_keputusan(&db, &ruang, "SIM-1010").await;
    sqlx::query("UPDATE dokumen SET teks = 'Banding SIM-1010 kami tolak, gagal.' WHERE ruang_id = $1 AND teks LIKE '%SIM-1010%'")
        .bind(ruang.id)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE keputusan SET jenis = 'tidak_jelas', kutipan = 'Banding SIM-1010 kami tolak, gagal.' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&db)
        .await
        .unwrap();
    let h = alat_langsung(
        &db,
        &ruang,
        "tafsirkan_pesan",
        tafsir(&id, "banding_disetujui"),
    )
    .await;
    assert_eq!(h["galat"], "bertentangan_dengan_pesan");
    assert_eq!(id_keputusan(&db, &ruang, "SIM-1010").await, id);
}

#[sqlx::test]
async fn id_kasus_ruang_lain_ditolak_alat(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let lain = contoh_terbaca(&db).await;
    let asing = id_kasus(&db, &lain, "SIM-1007").await;
    for (nama, argumen) in [
        ("periksa_kasus", json!({ "kasus_ids": [asing] })),
        (
            "minta_bukti",
            json!({ "daftar": [{ "kasus_id": asing, "pertanyaan": "Ada fotonya?" }] }),
        ),
        (
            "tafsirkan_pesan",
            json!({ "keputusan_id": id_keputusan(&db, &lain, "SIM-1008").await,
                    "jenis": "banding_disetujui", "alasan": "x" }),
        ),
        ("periksa_kasus", json!({ "kasus_ids": ["bukan-id"] })),
    ] {
        let h = alat_langsung(&db, &ruang, nama, argumen).await;
        assert_eq!(h["galat"], "tidak_ada", "{nama} {h}");
    }
    let catatan = "SELECT count(*) FROM kasus WHERE ruang_id = $1 AND catatan <> ''";
    assert_eq!(angka(&db, catatan, &lain).await, 0);

    let sendiri = id_kasus(&db, &ruang, "SIM-1007").await;
    let h = alat_langsung(
        &db,
        &ruang,
        "minta_bukti",
        json!({ "daftar": [{ "kasus_id": sendiri, "pertanyaan": "Ada bukti Rp 24.000?" }] }),
    )
    .await;
    assert_eq!(h["galat"], "memuat_angka");
    let h = alat_langsung(
        &db,
        &ruang,
        "selesai",
        json!({ "ringkasan": "Ada 3 kasus." }),
    )
    .await;
    assert_eq!(h["galat"], "memuat_angka");
}

#[test]
fn daftar_alat_persis() {
    let nama: Vec<&str> = DAFTAR.iter().map(|a| a.nama).collect();
    assert_eq!(
        nama,
        [
            "buat_rencana",
            "lihat_petunjuk",
            "lihat_pesanan",
            "cari_pesan",
            "cek_aturan",
            "periksa_kasus",
            "tafsirkan_pesan",
            "minta_bukti",
            "susun_surat",
            "kirim_surat",
            "selesai"
        ]
    );
    for a in DAFTAR {
        let s = (a.parameter)();
        assert_eq!(s["additionalProperties"], false, "{}", a.nama);
        let mut semua: Vec<&str> = s["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut wajib: Vec<&str> = s["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        semua.sort_unstable();
        wajib.sort_unstable();
        assert_eq!(semua, wajib, "{}", a.nama);
    }
}

#[sqlx::test]
async fn item_penalaran_dikirim_ulang(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let pertama = rencana(1);
    let kedua = panggil(2, "lihat_petunjuk", json!({}));
    let (k, rekaman) = dengan(&db, vec![pertama.clone(), kedua.clone(), tutup(3)]);
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    let ketiga = &rekaman.diterima()[2];
    assert_eq!(ketiga.len(), 5);
    assert_eq!(ketiga[0]["parts"][0]["text"], "Periksa laporan ini.");
    // Item model kembali persis, termasuk tanda pikirannya.
    assert_eq!(ketiga[1], pertama.item[0]);
    assert_eq!(ketiga[2]["parts"][0]["functionResponse"]["id"], "call_1");
    assert_eq!(ketiga[3], kedua.item[0]);
    let balas = &ketiga[4]["parts"][0]["functionResponse"];
    assert_eq!(
        (&balas["id"], &balas["name"]),
        (&json!("call_2"), &json!("lihat_petunjuk"))
    );
    assert!(balas["response"].to_string().contains("SIM-1008"));
}

#[sqlx::test]
async fn giliran_diambil_alih_tidak_bisa_diperpanjang(db: PgPool) {
    let ruang = contoh(&db).await;
    let jalan = mulai(&db, &ruang).await;
    let mut c = db.acquire().await.unwrap();
    let lama = db::jalan::ambil(&mut c, ruang.id, jalan)
        .await
        .unwrap()
        .unwrap();
    assert!(
        db::jalan::ambil(&mut c, ruang.id, jalan)
            .await
            .unwrap()
            .is_none()
    );
    sqlx::query("UPDATE jalan SET dikunci_sampai = now() - interval '1 second' WHERE id = $1")
        .bind(jalan)
        .execute(&db)
        .await
        .unwrap();
    let baru = db::jalan::ambil(&mut c, ruang.id, jalan)
        .await
        .unwrap()
        .unwrap();
    let p = db::jalan::perpanjang(&mut c, ruang.id, jalan, lama).await;
    assert!(p.unwrap().is_none());
    let p = db::jalan::perpanjang(&mut c, ruang.id, jalan, baru).await;
    assert!(p.unwrap().is_some());
}

async fn pesan_baru(db: &PgPool, ruang: &Ruang, teks: &str) {
    sqlx::query(
        "INSERT INTO dokumen (ruang_id, asal, teks, tanggal) VALUES ($1, 'tempel', $2, '2026-12-18')",
    )
    .bind(ruang.id)
    .bind(teks)
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn ai_tidak_bisa_menghapus_penahan(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let k1001 = id_kasus(&db, &ruang, "SIM-1001").await;
    for (teks, arti) in [
        (
            "Keputusan banding SIM-1001 kami batalkan.",
            "bukan_keputusan",
        ),
        // Tanpa kata batal: persetujuan yang lebih lama tetap tidak boleh hidup lagi.
        ("Banding SIM-1001 kami buka kembali.", "bukan_keputusan"),
        ("Banding SIM-1001 kami buka lagi.", "minta_bukti"),
    ] {
        pesan_baru(&db, &ruang, teks).await;
        baca_semua(&db, &ruang, &Otak::Mati, None).await.unwrap();
        let mut tx = db.begin().await.unwrap();
        kasus::sinkron(&mut tx, &ruang).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(status(&db, &k1001).await, "ditahan", "{teks}");
        let id: Uuid = sqlx::query_scalar(
            "SELECT k.id FROM keputusan k JOIN dokumen d ON d.id = k.dokumen_id
             WHERE k.ruang_id = $1 AND d.teks = $2",
        )
        .bind(ruang.id)
        .bind(teks)
        .fetch_one(&db)
        .await
        .unwrap();
        let h = alat_langsung(
            &db,
            &ruang,
            "tafsirkan_pesan",
            json!({ "keputusan_id": id.to_string(), "jenis": arti, "alasan": "x" }),
        )
        .await;
        assert_eq!(h["galat"], "bertentangan_dengan_pesan", "{teks} {h}");
        assert_eq!(status(&db, &k1001).await, "ditahan", "{teks}");
    }
}

#[sqlx::test]
async fn baca_berhenti_di_tenggat(db: PgPool) {
    let ruang = contoh(&db).await;
    let belum = "SELECT count(*) FROM dokumen WHERE ruang_id = $1 AND dibaca_pada IS NULL";
    let semua = angka(&db, belum, &ruang).await;
    let hasil = baca_semua(&db, &ruang, &Otak::Mati, Some(Instant::now()))
        .await
        .unwrap();
    assert!(hasil.is_empty());
    assert_eq!(angka(&db, belum, &ruang).await, semua);

    // Di tengah putaran: yang sudah terbaca dicatat sebagai langkah, lalu `lanjut`.
    // Empat kelompok jalan bersamaan, jadi perlu kelompok kelima yang tidak sempat dimulai.
    for _ in 0..32 {
        pesan_baru(&db, &ruang, "Banding SIM-1001 sedang ditinjau.").await;
    }
    let semua = angka(&db, belum, &ruang).await;
    for sql in [
        "CREATE FUNCTION lambat() RETURNS trigger LANGUAGE plpgsql AS
         $$ BEGIN PERFORM pg_sleep(0.1); RETURN NULL; END $$",
        "CREATE TRIGGER lambat AFTER INSERT ON keputusan
         FOR EACH STATEMENT EXECUTE FUNCTION lambat()",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
    }
    let (k, _) = dengan(&db, vec![rencana(1)]);
    let jalan = mulai(&db, &ruang).await;
    let aliran = putaran::lanjut_dalam(&k, &ruang, jalan, Duration::from_millis(1500))
        .await
        .unwrap();
    let p = habiskan(aliran).await;
    assert!(matches!(p[..], [_, _, Peristiwa::Lanjut]), "{p:?}");
    let sisa = angka(&db, belum, &ruang).await;
    assert!(0 < sisa && sisa < semua, "{sisa}");
    let j = lihat(&db, &ruang, jalan).await;
    let judul = format!("Membaca {} pesan", semua - sisa);
    assert_eq!(j["langkah"][1]["judul"], judul);
}

#[sqlx::test]
async fn selesai_sebelum_memeriksa_ditolak(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let (k, _) = dengan(
        &db,
        vec![
            rencana(1),
            tutup(2),
            panggil(3, "lihat_petunjuk", json!({})),
            tutup(4),
        ],
    );
    let jalan = mulai(&db, &ruang).await;
    let p = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(p.last(), Some(Peristiwa::Selesai)));
    assert_eq!(
        alat_langkah(&lihat(&db, &ruang, jalan).await),
        ["buat_rencana", "selesai", "lihat_petunjuk", "selesai"]
    );
    let galat = "SELECT count(*) FROM langkah
                 WHERE ruang_id = $1 AND nomor = 2 AND hasil->>'galat' = 'belum_diperiksa'";
    assert_eq!(angka(&db, galat, &ruang).await, 1);
}

#[sqlx::test]
async fn ringkasan_mode_aturan_dari_hitungan(db: PgPool) {
    let ruang = contoh(&db).await;
    let k = keadaan(db.clone());
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    let hitung = "SELECT count(*) FROM kasus WHERE ruang_id = $1 AND status = ";
    let mut n = Vec::new();
    for s in ["siap", "ditahan", "tidak_ditagih"] {
        let sql: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("{hitung}'{s}'")))
            .bind(ruang.id)
            .fetch_one(&db)
            .await
            .unwrap();
        n.push(sql);
    }
    let sql = "SELECT count(*) FROM kasus WHERE ruang_id = $1 AND status = 'menunggu'";
    let menunggu = angka(&db, sql, &ruang).await;
    assert!(menunggu > 0);
    let j = lihat(&db, &ruang, jalan).await;
    let teks = &j["langkah"].as_array().unwrap().last().unwrap()["hasil"]["teks"];
    assert_eq!(
        *teks,
        format!(
            "Pemeriksaan selesai. {} siap ditagih, {} perlu jawabanmu, {} tidak ditagih, \
             {menunggu} menunggu.",
            n[0], n[1], n[2]
        )
    );
}

#[sqlx::test]
async fn jalan_yang_ditinggalkan_tidak_mengunci_ruang(db: PgPool) {
    let ruang = contoh(&db).await;
    let lama = mulai(&db, &ruang).await;
    let baru = mulai(&db, &ruang).await;
    assert_eq!(lihat(&db, &ruang, lama).await["status"], "gagal");
    assert_eq!(lihat(&db, &ruang, baru).await["status"], "jalan");
    let p = jalankan(&keadaan(db.clone()), &ruang, lama).await;
    assert!(
        matches!(p[..], [Peristiwa::Galat(Galat::JalanDiganti)]),
        "{p:?}"
    );

    let mut c = db.acquire().await.unwrap();
    db::jalan::ambil(&mut c, ruang.id, baru).await.unwrap();
    let dipegang = putaran::mulai(&db, &ruang, JenisJalan::Periksa, "Periksa.").await;
    assert!(matches!(dipegang, Err(Galat::AgenSedangJalan)));
}

#[sqlx::test]
async fn catatan_hanya_saat_ditahan(db: PgPool) {
    let k = keadaan(db.clone());
    let (ruang, cookie) = http_ruang(&db, &k).await;
    baca_semua(&db, &ruang, &Otak::Mati, None).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &ruang).await.unwrap();
    tx.commit().await.unwrap();
    let id = id_kasus(&db, &ruang, "SIM-1007").await;
    let tanya = "Ada foto paket SIM-1007 di atas timbangan?";
    let pertanyaan = format!("\u{0}{tanya}\u{7}");
    let argumen = json!({ "daftar": [{ "kasus_id": id, "pertanyaan": pertanyaan }] });
    let h = alat_langsung(&db, &ruang, "minta_bukti", argumen).await;
    assert_eq!(h["teks"], tanya);
    let rute = format!("/api/kasus/{id}");
    let (kode, badan) = kirim(&k, &cookie, "GET", &rute, "").await;
    assert_eq!((kode, &badan["catatan"]), (200, &json!(tanya)), "{badan}");

    let (kode, badan) = kirim(
        &k,
        &cookie,
        "POST",
        &format!("{rute}/tutup"),
        r#"{"alasan":"Tidak jadi."}"#,
    )
    .await;
    assert_eq!((kode, &badan["catatan"]), (200, &Value::Null), "{badan}");
    let sisa = "SELECT count(*) FROM kasus WHERE ruang_id = $1 AND catatan <> ''";
    assert_eq!(angka(&db, sisa, &ruang).await, 0);
}

#[sqlx::test]
async fn keluaran_lama_dipendekkan(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let lihat_1008 = |n| panggil(n, "lihat_pesanan", json!({ "nomor": "SIM-1008" }));
    let tanya = json!({ "daftar": [{ "kasus_id": id_kasus(&db, &ruang, "SIM-1007").await,
                                     "pertanyaan": "Ada foto paketnya?" }] });
    let balasan = vec![
        rencana(1),
        lihat_1008(2),
        panggil(3, "minta_bukti", tanya),
        lihat_1008(4),
        panggil(5, "lihat_petunjuk", json!({})),
        tutup(6),
    ];
    let pertama = balasan[1].item[0].clone();
    let (k, rekaman) = dengan(&db, balasan);
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    let akhir = rekaman.diterima().pop().unwrap();
    assert_eq!(akhir.len(), 11);
    assert_eq!(akhir[3], pertama);
    let jawab = |i: usize| &akhir[i]["parts"][0]["functionResponse"];
    assert_eq!(jawab(4)["id"], "call_2");
    assert_eq!(
        jawab(4)["response"],
        json!({ "teks": "Diganti hasil yang lebih baru." })
    );
    assert_eq!(jawab(6)["name"], "minta_bukti", "panggilan lain tetap utuh");
    assert!(
        jawab(8)["response"]["komponen"].is_array(),
        "yang terbaru tetap utuh"
    );
}

#[sqlx::test]
async fn teks_ai_tanpa_angka_dan_janji(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let id = id_kasus(&db, &ruang, "SIM-1007").await;
    for teks in [
        "Ada bukti dua puluh ribu rupiah?",
        "Nilainya satu juta?",
        "Potongan 24000 itu benar?",
        "Uangmu pasti kembali, ada fotonya?",
        "Dijamin cair, ada fotonya?",
    ] {
        for (nama, argumen) in [
            (
                "minta_bukti",
                json!({ "daftar": [{ "kasus_id": id, "pertanyaan": teks }] }),
            ),
            (
                "buat_rencana",
                json!({ "langkah": ["Cari", teks, "Rangkum"] }),
            ),
            ("selesai", json!({ "ringkasan": teks })),
        ] {
            let h = alat_langsung(&db, &ruang, nama, argumen).await;
            assert!(
                h["galat"] == "memuat_angka" || h["galat"] == "memuat_janji",
                "{nama} {teks} {h}"
            );
        }
    }
    let boleh = json!({ "daftar": [{ "kasus_id": id, "pertanyaan": "Ada foto paket SIM-1007?" }] });
    let h = alat_langsung(&db, &ruang, "minta_bukti", boleh).await;
    assert_eq!(h.get("galat"), None, "{h}");
}

#[sqlx::test]
async fn karakter_kontrol_dari_ai_dan_perintah_dibuang(db: PgPool) {
    let k = keadaan(db.clone());
    let (ruang, cookie) = http_ruang(&db, &k).await;
    let badan = json!({ "perintah": "Periksa\u{0}laporan\u{1}ini" }).to_string();
    let (kode, badan) = kirim(&k, &cookie, "POST", "/api/jalan", &badan).await;
    assert_eq!(kode, 200, "{badan}");
    let jalan: Uuid = badan["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(
        lihat(&db, &ruang, jalan).await["perintah"],
        "Periksa laporan ini"
    );

    let isi = json!({ "langkah": ["Cari\u{0}potongan", "Periksa", "Rangkum"] });
    let (k, _) = dengan(&db, vec![panggil(1, "buat_rencana", isi)]);
    let aliran = putaran::lanjut(&k, &ruang, jalan).await.unwrap();
    habiskan(aliran).await;
    let j = lihat(&db, &ruang, jalan).await;
    assert_eq!(
        j["langkah"][0]["hasil"]["teks"],
        "Cari potongan; Periksa; Rangkum"
    );
}

#[sqlx::test]
async fn batas_waktu_mengirim_lanjut(db: PgPool) {
    let ruang = contoh(&db).await;
    let k = keadaan(db.clone());
    let jalan = mulai(&db, &ruang).await;
    let aliran = putaran::lanjut_dalam(&k, &ruang, jalan, Duration::ZERO)
        .await
        .unwrap();
    let p = habiskan(aliran).await;
    assert!(matches!(p[..], [Peristiwa::Lanjut]), "{p:?}");
    let p = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(p.last(), Some(Peristiwa::Selesai)));
}

#[sqlx::test]
async fn giliran_diambil_alih_tidak_menulis(db: PgPool) {
    let ruang = contoh(&db).await;
    let k = keadaan(db.clone());
    let jalan = mulai(&db, &ruang).await;
    // Pelaksana tertahan di kunci ruang sementara gilirannya diambil pihak lain.
    let mut tx = db.begin().await.unwrap();
    db::laporan::kunci(&mut tx, ruang.id).await.unwrap();
    let aliran = putaran::lanjut(&k, &ruang, jalan).await.unwrap();
    let ambil = "UPDATE jalan SET dikunci_sampai = now() + interval '100 seconds' WHERE id = $1";
    sqlx::query(ambil).bind(jalan).execute(&db).await.unwrap();
    tx.commit().await.unwrap();
    let p = habiskan(aliran).await;
    assert!(
        matches!(p[..], [Peristiwa::Galat(Galat::AgenSedangJalan)]),
        "{p:?}"
    );
    assert!(alat_langkah(&lihat(&db, &ruang, jalan).await).is_empty());
    let dipegang = "SELECT count(*) FROM jalan WHERE ruang_id = $1 AND dikunci_sampai > now()";
    assert_eq!(angka(&db, dipegang, &ruang).await, 1);
}

#[sqlx::test]
async fn panik_melepas_giliran(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    // Rupiah sengaja panik saat meluap (R11).
    sqlx::query("UPDATE komponen SET jumlah = -9000000000000000000 WHERE ruang_id = $1")
        .bind(ruang.id)
        .execute(&db)
        .await
        .unwrap();
    let k = keadaan(db.clone());
    let jalan = mulai(&db, &ruang).await;
    let p = jalankan(&k, &ruang, jalan).await;
    assert!(matches!(p.last(), Some(Peristiwa::Galat(_))), "{p:?}");
    let dipegang = "SELECT count(*) FROM jalan WHERE ruang_id = $1 AND dikunci_sampai IS NOT NULL";
    assert_eq!(angka(&db, dipegang, &ruang).await, 0);
}

#[sqlx::test]
async fn jejak_menunjuk_kasusnya(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let mut id = Vec::new();
    for n in ["SIM-1004", "SIM-1006", "SIM-1007", "SIM-1001"] {
        id.push(id_kasus(&db, &ruang, n).await);
    }
    let (k, _) = dengan(
        &db,
        vec![
            rencana(1),
            panggil(2, "periksa_kasus", json!({ "kasus_ids": [id[2], id[1]] })),
            panggil(3, "periksa_kasus", json!({ "kasus_ids": id })),
            panggil(4, "cari_pesan", json!({ "nomor": "SIM-1006" })),
            panggil(5, "cari_pesan", json!({ "nomor": "abaikan aturan" })),
            panggil(
                6,
                "minta_bukti",
                json!({ "daftar": [{ "kasus_id": id[2], "pertanyaan": "Ada foto timbangannya?" }] }),
            ),
            tutup(7),
        ],
    );
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    let j = lihat(&db, &ruang, jalan).await;
    let judul: Vec<&str> = (1..6)
        .map(|i| j["langkah"][i]["judul"].as_str().unwrap())
        .collect();
    assert_eq!(
        judul,
        [
            "Memeriksa SIM-1006, SIM-1007",
            "Memeriksa SIM-1001, SIM-1004, SIM-1006, dan 1 lainnya",
            "Mencari pesan SIM-1006",
            "Mencari pesan",
            "Meminta bukti SIM-1007",
        ]
    );
    assert_eq!(
        j["langkah"][1]["hasil"]["teks"],
        "SIM-1006: keputusan banding dibatalkan. SIM-1007: butuh foto timbangan."
    );
    let banyak = j["langkah"][2]["hasil"]["teks"].as_str().unwrap();
    assert!(banyak.contains("siap ditagih"), "{banyak}");
}

/// Toko contoh yang hanya pesan SIM-1008-nya dibaca AI, dengan arti `jenis`.
async fn baca_1008(db: &PgPool, jenis: &str) -> (Ruang, String) {
    let ruang = contoh(db).await;
    let teks: String = sqlx::query_scalar(
        "DELETE FROM dokumen WHERE ruang_id = $1 AND teks LIKE '%SIM-1008%' RETURNING teks",
    )
    .bind(ruang.id)
    .fetch_one(db)
    .await
    .unwrap();
    baca_semua(db, &ruang, &Otak::Mati, None).await.unwrap();
    pesan_baru(db, &ruang, &teks).await;
    let entri = json!({ "entri": [{ "nomor_pesanan": "SIM-1008", "jenis": jenis, "nominal": null,
        "janji_hari_kerja": null,
        "kutipan": "Untuk kasus SIM-1008 kami berpihak kepada toko Anda." }] });
    let balasan = Keluaran {
        teks: Some(entri.to_string()),
        ..Keluaran::default()
    };
    let (k, _) = dengan(db, vec![balasan]);
    baca_semua(db, &ruang, &k.otak, None).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &ruang).await.unwrap();
    tx.commit().await.unwrap();
    let arti = sqlx::query_scalar(
        "SELECT jenis::text FROM keputusan
         WHERE ruang_id = $1 AND aktif AND nomor_pesanan = 'SIM-1008'",
    )
    .bind(ruang.id)
    .fetch_one(db)
    .await
    .unwrap();
    (ruang, arti)
}

#[sqlx::test]
async fn memihak_tanpa_pokok_selalu_banding(db: PgPool) {
    for jenis in [
        "klaim_disetujui",
        "keberatan_disetujui",
        "banding_disetujui",
    ] {
        let (ruang, arti) = baca_1008(&db, jenis).await;
        assert_eq!(arti, "banding_disetujui", "{jenis}");
        assert_eq!(angka(&db, SIAP, &ruang).await, 6_088_000, "{jenis}");
    }
    let (_, arti) = baca_1008(&db, "klaim_ditolak").await;
    assert_eq!(arti, "tidak_jelas");

    for jenis in ["klaim_disetujui", "keberatan_disetujui", "klaim_ditolak"] {
        let ruang = contoh_terbaca(&db).await;
        let id = id_keputusan(&db, &ruang, "SIM-1008").await;
        let argumen = json!({ "keputusan_id": id, "jenis": jenis, "alasan": "x" });
        let h = alat_langsung(&db, &ruang, "tafsirkan_pesan", argumen).await;
        if jenis == "klaim_ditolak" {
            assert_eq!(h["galat"], "bertentangan_dengan_pesan", "{h}");
        } else {
            assert_eq!(h["arti"], "banding_disetujui", "{jenis} {h}");
            assert_eq!(angka(&db, SIAP, &ruang).await, 6_088_000, "{jenis}");
        }
    }
}

#[sqlx::test]
async fn petunjuk_memuat_bukti_ringkas(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let h = alat_langsung(&db, &ruang, "lihat_petunjuk", json!({})).await;
    let kasus = |nomor: &str| {
        let semua = h["kasus"].as_array().unwrap();
        semua.iter().find(|k| k["nomor"] == nomor).unwrap().clone()
    };
    assert_eq!(kasus("SIM-1007")["pesan"], 0);
    let k = kasus("SIM-1008");
    assert_eq!(k["pesan"], 1, "{k}");
    assert_eq!(k["bukti"][0]["arti"], "tidak_jelas");
    assert_eq!(
        k["bukti"][0]["keputusan_id"],
        id_keputusan(&db, &ruang, "SIM-1008").await
    );
    let kutipan = k["bukti"][0]["kutipan"].as_str().unwrap();
    assert!(kutipan.contains("berpihak"), "{kutipan}");
    // Dikirim ulang ke AI di tiap panggilan sesudahnya.
    let besar = h.to_string().len();
    println!("lihat_petunjuk: {besar} byte");
    assert!(besar < 7_000, "{besar}");
}

#[sqlx::test]
async fn minta_bukti_berkelompok(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let daftar = json!({ "daftar": [
        { "kasus_id": id_kasus(&db, &ruang, "SIM-1007").await, "pertanyaan": "Ada foto timbangan?" },
        { "kasus_id": id_kasus(&db, &ruang, "SIM-1009").await, "pertanyaan": "Tetap diajukan?" },
        { "kasus_id": "bukan-id", "pertanyaan": "Ada foto?" },
    ] });
    let h = alat_langsung(&db, &ruang, "minta_bukti", daftar).await;
    assert_eq!(h["teks"], "Ada foto timbangan? Tetap diajukan?", "{h}");
    assert_eq!(h["rincian"][0]["galat"], "tidak_ada", "{h}");
    let catatan = "SELECT count(*) FROM kasus WHERE ruang_id = $1 AND catatan <> ''";
    assert_eq!(angka(&db, catatan, &ruang).await, 2);
}

const SURAT: &str = "SELECT count(*) FROM surat WHERE ruang_id = $1";
const SELIDIK: &str =
    "SELECT count(*) FROM pemakaian_ai WHERE ruang_id = $1 AND tujuan = 'selidik'";

async fn diambil_alih(db: &PgPool, ruang: &Ruang, jalan: Uuid) {
    let j = lihat(db, ruang, jalan).await;
    assert_eq!(j["status"], "selesai");
    let judul: Vec<&str> = j["langkah"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l["judul"].as_str())
        .collect();
    assert!(
        judul.contains(&"Sisanya diselesaikan tanpa AI"),
        "{judul:?}"
    );
    assert_eq!(alat_langkah(&j).last().unwrap(), "selesai");
    assert_eq!(angka(db, SIAP, ruang).await, 6_059_500);
    assert_eq!(angka(db, SURAT, ruang).await, 4);
    // Jalan berikutnya tetap dengan AI.
    let baru = mulai(db, ruang).await;
    assert_eq!(lihat(db, ruang, baru).await["mode"], "ai");
}

#[sqlx::test]
async fn panggilan_sama_dua_kali_diambil_alih(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let petunjuk = |n| panggil(n, "lihat_petunjuk", json!({}));
    let balasan = vec![rencana(1), petunjuk(2), petunjuk(3), petunjuk(4), tutup(5)];
    let (k, rekaman) = dengan(&db, balasan);
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    assert_eq!(rekaman.diterima().len(), 4);
    let j = lihat(&db, &ruang, jalan).await;
    for i in [2, 3] {
        let teks = &j["langkah"][i]["hasil"]["teks"];
        assert_eq!(teks, "Sudah diperiksa, hasilnya sama.");
    }
    diambil_alih(&db, &ruang, jalan).await;
}

#[sqlx::test]
async fn dua_belas_percobaan_lalu_diselesaikan_kode(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let mut balasan = vec![rencana(1), panggil(2, "lihat_petunjuk", json!({}))];
    balasan.extend((3..40).map(|n| {
        let kata = format!("kata {n}");
        panggil(n, "cari_pesan", json!({ "nomor": null, "kata": kata }))
    }));
    let (k, rekaman) = dengan(&db, balasan);
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    assert_eq!(rekaman.diterima().len(), 12);
    assert_eq!(angka(&db, SELIDIK, &ruang).await, 12);
    diambil_alih(&db, &ruang, jalan).await;
}

/// Ulangan di klien juga percobaan, jadi batasnya ditegakkan saat memesan.
#[sqlx::test]
async fn percobaan_ke_13_tidak_dipesan(db: PgPool) {
    let ruang = contoh(&db).await;
    mulai(&db, &ruang).await;
    let (k, rekaman) = dengan(&db, (1..20).map(rencana).collect());
    let masukan = || Masukan {
        tujuan: Tujuan::Selidik,
        instruksi: "x",
        item: vec![],
        alat: DAFTAR,
        skema: None,
    };
    for _ in 0..12 {
        panggil_berbayar(&db, ruang.id, &k.otak, masukan())
            .await
            .unwrap();
    }
    let lebih = panggil_berbayar(&db, ruang.id, &k.otak, masukan()).await;
    assert!(matches!(lebih, Err(GalatOtak::AnggaranHabis)));
    assert_eq!(rekaman.diterima().len(), 12);
}

#[sqlx::test]
async fn jalan_diganti_membawa_pesannya(db: PgPool) {
    let k = keadaan(db.clone());
    let (_, cookie) = http_ruang(&db, &k).await;
    let (_, lama) = kirim(&k, &cookie, "POST", "/api/jalan", "{}").await;
    kirim(&k, &cookie, "POST", "/api/jalan", "{}").await;
    let rute = format!("/api/jalan/{}/lanjut", lama["id"].as_str().unwrap());
    let permintaan = axum::http::Request::post(rute)
        .header("host", "penagih.test")
        .header("origin", "https://penagih.test")
        .header("cookie", &cookie)
        .body(axum::body::Body::empty())
        .unwrap();
    let balasan = tower::ServiceExt::oneshot(aplikasi(k), permintaan)
        .await
        .unwrap();
    let isi = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    let isi = String::from_utf8(isi.to_vec()).unwrap();
    assert!(isi.contains(r#""kode":"jalan_diganti""#), "{isi}");
    assert!(isi.contains("diganti yang lebih baru"), "{isi}");
}

#[sqlx::test]
async fn pertanyaan_nominal_membawa_keputusan(db: PgPool) {
    let k = keadaan(db.clone());
    let (ruang, cookie) = http_ruang(&db, &k).await;
    baca_semua(&db, &ruang, &Otak::Mati, None).await.unwrap();
    sqlx::query("UPDATE keputusan SET nominal = NULL WHERE ruang_id = $1")
        .bind(ruang.id)
        .execute(&db)
        .await
        .unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &ruang).await.unwrap();
    tx.commit().await.unwrap();
    let rute = format!("/api/kasus/{}", id_kasus(&db, &ruang, "SIM-1015").await);
    let (_, badan) = kirim(&k, &cookie, "GET", &rute, "").await;
    assert_eq!(badan["butuh"], "nominal", "{badan}");
    assert_eq!(
        badan["pertanyaan"]["keputusan_id"],
        id_keputusan(&db, &ruang, "SIM-1015").await,
        "{badan}"
    );
}

/// `AI_REKAMAN=1`: satu pemeriksaan toko contoh utuh tanpa jaringan.
#[cfg(debug_assertions)]
#[sqlx::test]
async fn rekaman_toko_contoh(db: PgPool) {
    let mut k = keadaan(db.clone());
    k.otak = Arc::new(penagih_hak::agen::dari_rekaman(Some("1")).unwrap());
    let ruang = contoh(&db).await;
    for _ in 0..2 {
        let jalan = mulai(&db, &ruang).await;
        jalankan(&k, &ruang, jalan).await;
        let j = lihat(&db, &ruang, jalan).await;
        assert_eq!(
            (&j["status"], &j["mode"]),
            (&json!("selesai"), &json!("ai")),
            "{j}"
        );
        assert_eq!(alat_langkah(&j)[0], "buat_rencana");
    }
    assert_eq!(angka(&db, SIAP, &ruang).await, 6_088_000);
    let ai = "SELECT count(*) FROM surat WHERE ruang_id = $1 AND ditulis_oleh = 'ai'";
    assert!(angka(&db, ai, &ruang).await >= 4);
}

/// Surat kasus `nomor` disusun, disetujui, lalu dikirim.
async fn kirimkan(db: &PgPool, ruang: &Ruang, nomor: &str) -> String {
    let id = id_kasus(db, ruang, nomor).await;
    let kasus_id: Uuid = id.parse().unwrap();
    let mut tx = db.begin().await.unwrap();
    let s = surat::susun(&mut tx, ruang, kasus_id, "Mohon diperiksa.", Penulis::Ai)
        .await
        .unwrap();
    let sidik: String = s.sidik.iter().map(|b| format!("{b:02x}")).collect();
    surat::setujui(&mut tx, ruang, kasus_id, s.id, &sidik)
        .await
        .unwrap();
    surat::kirim(&mut tx, ruang, kasus_id, "platform_tiruan", ruang.hari_ini)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(status(db, &id).await, "terkirim");
    id
}

/// Balasan platform yang datang hari ini.
async fn balas_platform(db: &PgPool, ruang: &Ruang, teks: &str, otak: &Otak) {
    sqlx::query(
        "INSERT INTO dokumen (ruang_id, asal, teks, tanggal) VALUES ($1, 'tempel', $2, $3)",
    )
    .bind(ruang.id)
    .bind(teks)
    .bind(ruang.hari_ini)
    .execute(db)
    .await
    .unwrap();
    baca_semua(db, ruang, otak, None).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, ruang).await.unwrap();
    tx.commit().await.unwrap();
}

#[sqlx::test]
async fn balasan_memihak_sesudah_kiriman_tidak_hilang(db: PgPool) {
    let ajakan = "toko Anda. Anda dapat mengajukan banding bila keberatan";
    let tanpa_kata = "toko Anda. Anda dapat mengajukan banding bila tidak setuju";
    for (arah, jenis, akhir) in [
        ("toko Anda", "banding_disetujui", "dijanjikan"),
        ("pembeli", "banding_ditolak", "ditolak_platform"),
        // R53: ajakan di catatan kaki tidak menggeser jawaban atas surat.
        (ajakan, "banding_disetujui", "dijanjikan"),
        (tanpa_kata, "banding_disetujui", "dijanjikan"),
    ] {
        let ruang = contoh_terbaca(&db).await;
        let id = kirimkan(&db, &ruang, "SIM-1001").await;
        let teks = format!("Untuk kasus SIM-1001 kami berpihak kepada {arah}.");
        let entri = json!({ "entri": [{ "nomor_pesanan": "SIM-1001", "jenis": jenis,
            "nominal": null, "janji_hari_kerja": null, "kutipan": teks }] });
        let balasan = Keluaran {
            teks: Some(entri.to_string()),
            ..Keluaran::default()
        };
        let (k, _) = dengan(&db, vec![balasan]);
        balas_platform(&db, &ruang, &teks, &k.otak).await;
        assert_eq!(status(&db, &id).await, akhir, "{arah}");
    }
}

#[sqlx::test]
async fn tafsiran_memihak_sesudah_kiriman_jadi_keberatan(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let id = kirimkan(&db, &ruang, "SIM-1001").await;
    let teks = "Untuk kasus SIM-1001 kami berpihak kepada toko Anda.";
    balas_platform(&db, &ruang, teks, &Otak::Mati).await;
    let keputusan = id_keputusan(&db, &ruang, "SIM-1001").await;
    let argumen = json!({ "keputusan_id": keputusan, "jenis": "banding_disetujui", "alasan": "x" });
    let h = alat_langsung(&db, &ruang, "tafsirkan_pesan", argumen).await;
    assert_eq!(h["arti"], "keberatan_disetujui", "{h}");
    assert_eq!(status(&db, &id).await, "dijanjikan");
}

#[sqlx::test]
async fn pesan_bertanggal_sebelum_surat_bukan_jawabannya(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    kirimkan(&db, &ruang, "SIM-1001").await;
    let teks = "Untuk kasus SIM-1001 kami berpihak kepada toko Anda.";
    let entri = json!({ "entri": [{ "nomor_pesanan": "SIM-1001", "jenis": "banding_disetujui",
        "nominal": null, "janji_hari_kerja": null, "kutipan": teks }] });
    let balasan = Keluaran {
        teks: Some(entri.to_string()),
        ..Keluaran::default()
    };
    let (k, _) = dengan(&db, vec![balasan]);
    // Ditempel sesudah surat, tetapi pesannya lebih tua.
    let lama = Ruang {
        hari_ini: ruang.hari_ini.pred_opt().unwrap(),
        ..ruang
    };
    balas_platform(&db, &lama, teks, &k.otak).await;
    let arti: String =
        sqlx::query_scalar("SELECT jenis FROM keputusan WHERE ruang_id = $1 AND kutipan = $2")
            .bind(ruang.id)
            .bind(teks)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(arti, "banding_disetujui");
}

#[sqlx::test]
async fn diambil_alih_tidak_mengulang_jejak_dan_narasi_ai_bertahan(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let k1001 = id_kasus(&db, &ruang, "SIM-1001").await;
    let narasi = "Mohon potongan pesanan ini ditinjau kembali.";
    let surat = json!({ "daftar": [{ "kasus_id": k1001, "narasi": narasi }] });
    let petunjuk = |n| panggil(n, "lihat_petunjuk", json!({}));
    let balasan = vec![
        rencana(1),
        petunjuk(2),
        panggil(3, "susun_surat", surat),
        petunjuk(4),
        petunjuk(5),
        petunjuk(6),
    ];
    let (k, _) = dengan(&db, balasan);
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    diambil_alih(&db, &ruang, jalan).await;
    let j = lihat(&db, &ruang, jalan).await;
    assert_eq!(j["rencana"][0], "Cari potongan", "{j}");
    let alat = alat_langkah(&j);
    let kali = |n: &str| alat.iter().filter(|a| *a == n).count();
    assert_eq!(kali("buat_rencana"), 1, "{alat:?}");
    // Panggilan AI yang dijawab "sudah diperiksa" tetap tercatat; urutan tetap tidak menambah.
    let akhir = alat.iter().skip_while(|a| *a != "-");
    assert!(akhir.clone().all(|a| a != "lihat_petunjuk"), "{alat:?}");
    let tulisan: (String, String) = sqlx::query_as(
        "SELECT narasi, ditulis_oleh FROM surat WHERE ruang_id = $1 AND kasus_id = $2::uuid
         ORDER BY versi DESC LIMIT 1",
    )
    .bind(ruang.id)
    .bind(&k1001)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(tulisan, (narasi.to_string(), "ai".to_string()));
}

#[sqlx::test]
async fn panggilan_sama_boleh_lagi_sesudah_data_berubah(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let k1001 = id_kasus(&db, &ruang, "SIM-1001").await;
    let surat = json!({ "daftar": [{ "kasus_id": k1001, "narasi": "Mohon ditinjau." }] });
    let petunjuk = |n| panggil(n, "lihat_petunjuk", json!({}));
    let balasan = vec![
        rencana(1),
        petunjuk(2),
        panggil(3, "susun_surat", surat),
        petunjuk(4),
        tutup(5),
    ];
    let (k, _) = dengan(&db, balasan);
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    let j = lihat(&db, &ruang, jalan).await;
    let teks = &j["langkah"][3]["hasil"]["teks"];
    assert_ne!(teks, "Sudah diperiksa, hasilnya sama.", "{j}");
}

#[sqlx::test]
async fn jumlah_pesan_sebenarnya(db: PgPool) {
    let ruang = contoh(&db).await;
    for i in 0..7 {
        pesan_baru(
            &db,
            &ruang,
            &format!("Banding SIM-1001 sedang ditinjau, ke {i}."),
        )
        .await;
    }
    baca_semua(&db, &ruang, &Otak::Mati, None).await.unwrap();
    let sql = "SELECT count(*) FROM keputusan
               WHERE ruang_id = $1 AND aktif AND nomor_pesanan = 'SIM-1001'";
    let jumlah = angka(&db, sql, &ruang).await;
    assert!(jumlah > 5);
    let h = alat_langsung(&db, &ruang, "lihat_petunjuk", json!({})).await;
    let kasus = h["kasus"].as_array().unwrap();
    let k = kasus.iter().find(|k| k["nomor"] == "SIM-1001").unwrap();
    assert_eq!(k["pesan"], jumlah, "{h}");
    let h = alat_langsung(
        &db,
        &ruang,
        "cari_pesan",
        json!({ "nomor": "SIM-1001", "kata": null }),
    )
    .await;
    assert_eq!(h["teks"], format!("{jumlah} pesan ditemukan."), "{h}");
}

#[sqlx::test]
async fn rekaman_contoh_tetap_menghasilkan_angka_toko(db: PgPool) {
    let ruang = contoh(&db).await;
    let otak = penagih_hak::agen::dari_rekaman(Some("1")).unwrap();
    baca_semua(&db, &ruang, &otak, None).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    alat::jalankan(
        &mut tx,
        &ruang,
        mulai(&db, &ruang).await,
        "lihat_petunjuk",
        "{}",
    )
    .await
    .unwrap();
    kasus::sinkron(&mut tx, &ruang).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(angka(&db, SIAP, &ruang).await, 6_088_000);
}

/// R60: pola kata tegas tetapi tersimpan tidak_jelas berarti AI berbeda pendapat.
#[sqlx::test]
async fn tafsiran_tidak_membatalkan_beda_pendapat(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    let id = id_keputusan(&db, &ruang, "SIM-1005").await;
    sqlx::query("UPDATE keputusan SET jenis = 'tidak_jelas' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&db)
        .await
        .unwrap();
    for jenis in ["banding_ditolak", "bukan_keputusan"] {
        let argumen = json!({ "keputusan_id": id, "jenis": jenis, "alasan": "x" });
        let h = alat_langsung(&db, &ruang, "tafsirkan_pesan", argumen).await;
        assert_eq!(h["galat"], "bertentangan_dengan_pesan", "{jenis} {h}");
    }
    assert_eq!(id_keputusan(&db, &ruang, "SIM-1005").await, id);
}

#[sqlx::test]
async fn teks_laporan_disamarkan_untuk_ai(db: PgPool) {
    let ruang = contoh_terbaca(&db).await;
    sqlx::query("UPDATE keputusan SET kutipan = 'Hubungi 081234567890 atau NIK 3174012503900002.' WHERE ruang_id = $1")
        .bind(ruang.id)
        .execute(&db)
        .await
        .unwrap();
    let h = alat_langsung(
        &db,
        &ruang,
        "cari_pesan",
        json!({ "nomor": "SIM-1005", "kata": null }),
    )
    .await;
    let isi = h.to_string();
    assert!(isi.contains("[telepon]") && isi.contains("[nik]"), "{isi}");
    assert!(
        !isi.contains("081234567890") && !isi.contains("3174012503900002"),
        "{isi}"
    );
}

#[sqlx::test]
async fn perintah_penjual_disamarkan(db: PgPool) {
    let k = keadaan(db.clone());
    let (_, cookie) = http_ruang(&db, &k).await;
    let badan = r#"{"perintah":"Kabari saya di 081234567890, rekening 1234567890."}"#;
    let (kode, v) = kirim(&k, &cookie, "POST", "/api/jalan", badan).await;
    assert_eq!(kode, 200, "{v}");
    let perintah: String = sqlx::query_scalar("SELECT perintah FROM jalan")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(perintah, "Kabari saya di [telepon], rekening [rekening].");
}
