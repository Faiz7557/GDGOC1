mod bersama;

use bersama::{keadaan, minta_lengkap};
use futures_util::{Stream, StreamExt};
use penagih_hak::{
    Keadaan,
    agen::{
        Keluaran, Otak, Pakai, Panggilan, Rekaman,
        alat::{self, DAFTAR},
        baca::baca_semua,
        putaran::{self, JenisJalan, Peristiwa},
    },
    aplikasi, db, kasus,
    rute::ruang::{Mode, Ruang},
    simulasi,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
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
    baca_semua(db, &ruang, &Otak::Mati).await.unwrap();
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
    let surat = json!({ "kasus_id": k1008, "narasi": "Mohon dikembalikan." });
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
                json!({ "kasus_id": id_kasus(&db, &ruang, "SIM-1007").await,
                        "pertanyaan": "Ada foto paketnya di atas timbangan?" }),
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
        let galat = l["hasil"].get("galat");
        if i == 9 || i == 10 {
            assert_eq!(galat, Some(&json!("belum_tersedia")));
        } else {
            assert_eq!(galat, None, "{l}");
        }
    }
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
    let mut balasan = vec![rencana(1)];
    balasan.extend((2..40).map(|n| panggil(n, "cek_aturan", json!({ "jenis": "pph_agustus" }))));
    let (k, rekaman) = dengan(&db, balasan);
    let jalan = mulai(&db, &ruang).await;
    jalankan(&k, &ruang, jalan).await;
    let j = lihat(&db, &ruang, jalan).await;
    let nama = alat_langkah(&j);
    assert_eq!(nama.len(), 31);
    assert_eq!(nama[30], "selesai");
    assert_eq!(j["status"], "selesai");
    assert_eq!(rekaman.diterima().len(), 30);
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
            json!({ "kasus_id": asing, "pertanyaan": "Ada fotonya?" }),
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
        json!({ "kasus_id": sendiri, "pertanyaan": "Ada bukti Rp 24.000?" }),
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
