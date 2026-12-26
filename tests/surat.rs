mod bersama;

use bersama::{keadaan, minta_lengkap};
use futures_util::StreamExt;
use penagih_hak::{
    Keadaan,
    agen::{
        Keluaran, Otak, Pakai, Panggilan, Rekaman,
        alat::{self, DAFTAR},
        baca::baca_semua,
        putaran::{self, JenisJalan},
    },
    aplikasi, db,
    galat::Galat,
    kasus,
    rute::ruang::{Mode, Ruang},
    simulasi,
    surat::{self, Penulis},
    uang::Rupiah,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{AssertSqlSafe, PgPool};
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

const NARASI: &str = "Mohon dana ini dikembalikan sesuai keputusan platform. Terima kasih.";

struct Toko {
    k: Keadaan,
    ruang: Ruang,
    cookie: String,
}

/// Toko contoh dengan pesan terbaca dan kasusnya sudah ada, punya cookie untuk rute.
async fn toko(db: &PgPool) -> Toko {
    let token: String = sqlx::query_scalar("SELECT gen_random_uuid()::text")
        .fetch_one(db)
        .await
        .unwrap();
    let id: Uuid = sqlx::query_scalar("INSERT INTO ruang (sidik_token) VALUES ($1) RETURNING id")
        .bind(&Sha256::digest(&token)[..])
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
    baca_semua(db, &ruang, &Otak::Mati, None).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &ruang).await.unwrap();
    tx.commit().await.unwrap();
    Toko {
        k: keadaan(db.clone()),
        ruang,
        cookie: format!("ruang={token}"),
    }
}

async fn kirim(t: &Toko, metode: &str, rute: &str, badan: Value) -> (u16, Value) {
    let header = [
        ("host", "penagih.test"),
        ("origin", "https://penagih.test"),
        ("cookie", t.cookie.as_str()),
    ];
    let badan = if badan.is_null() {
        String::new()
    } else {
        badan.to_string()
    };
    let app = aplikasi(t.k.clone());
    let (kode, _, balasan) = minta_lengkap(app, metode, rute, &header, &badan).await;
    (kode, balasan)
}

async fn id_kasus(db: &PgPool, t: &Toko, nomor: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT k.id FROM kasus k JOIN pesanan p ON p.id = k.pesanan_id
         WHERE k.ruang_id = $1 AND p.nomor = $2",
    )
    .bind(t.ruang.id)
    .bind(nomor)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn status(db: &PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM kasus WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn hitung(db: &PgPool, tabel: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {tabel}")))
        .fetch_one(db)
        .await
        .unwrap()
}

async fn susun(
    db: &PgPool,
    t: &Toko,
    kasus: Uuid,
    narasi: &str,
    penulis: Penulis,
) -> Result<surat::Surat, Galat> {
    let mut tx = db.begin().await.unwrap();
    let hasil = surat::susun(&mut tx, &t.ruang, kasus, narasi, penulis).await;
    if hasil.is_ok() {
        tx.commit().await.unwrap();
    }
    hasil
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Surat baru untuk kasus itu, beserta badan permintaan setujuinya.
async fn siapkan(db: &PgPool, t: &Toko, nomor: &str) -> (Uuid, Value) {
    let id = id_kasus(db, t, nomor).await;
    let s = susun(db, t, id, NARASI, Penulis::Ai).await.unwrap();
    (
        id,
        json!({ "surat_id": s.id.to_string(), "sidik": hex(&s.sidik) }),
    )
}

async fn setujui(t: &Toko, kasus: Uuid, badan: &Value) -> (u16, Value) {
    let rute = format!("/api/kasus/{kasus}/setujui");
    kirim(t, "POST", &rute, badan.clone()).await
}

async fn lanjut(k: &Keadaan, ruang: &Ruang, jalan: &str) {
    let aliran = putaran::lanjut(k, ruang, jalan.parse().unwrap())
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(20), aliran.collect::<Vec<_>>())
        .await
        .expect("aliran tidak selesai");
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
async fn narasi_berangka_ditolak(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    for narasi in [
        "Mohon dikembalikan sebesar 5 juta.",
        "Mohon dikembalikan Rp yang terpotong.",
        "Nilainya dua ratus ribu rupiah.",
        "Sejuta lebih sudah terpotong.",
        "Kami pasti benar.",
        "Dana ini dijamin milik kami.",
        "Bila tidak dikembalikan, kami lapor polisi.",
        "Kami akan memviralkan hal ini.",
        "Sama seperti pesanan SIM-1003.",
        "",
    ] {
        for penulis in [Penulis::Ai, Penulis::Penjual] {
            let hasil = susun(&db, &t, id, narasi, penulis).await;
            assert!(matches!(hasil, Err(Galat::NarasiDitolak(_))), "{narasi}");
        }
        let rute = format!("/api/kasus/{id}/surat");
        let (kode, b) = kirim(&t, "POST", &rute, json!({ "narasi": narasi })).await;
        assert_eq!(
            (kode, &b["kode"]),
            (400, &json!("masukan_salah")),
            "{narasi}"
        );
    }
    assert_eq!(hitung(&db, "surat").await, 0);
    // Nomor pesanannya sendiri boleh disebut.
    let boleh = "Mohon tinjau pesanan SIM-1001 kami.";
    susun(&db, &t, id, boleh, Penulis::Ai).await.unwrap();
}

#[sqlx::test]
async fn isi_memuat_nominal_dan_baris(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    let s = susun(&db, &t, id, NARASI, Penulis::Ai).await.unwrap();
    let baris: i32 = sqlx::query_scalar(
        "SELECT c.baris FROM bukti b JOIN komponen c ON c.id = b.komponen_id WHERE b.kasus_id = $1",
    )
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    for bagian in [
        "Platform tiruan",
        "SIM-1001",
        NARASI,
        "Rp1.953.000",
        &format!("baris {baris}:"),
        "Banding Anda untuk SIM-1001 disetujui",
        "Menurut laporan sampai tanggal",
        "belum dikembalikan",
        "Ringkasan isi pasal",
        "Pasal 14 ayat (5)",
        "pasal.id",
    ] {
        assert!(s.isi.contains(bagian), "{bagian}\n{}", s.isi);
    }
    assert_eq!((s.versi, s.nominal), (1, Rupiah(1_953_000)));
    assert_eq!(
        s.sidik,
        surat::sidik(id, 1, "platform_tiruan", s.nominal, &s.isi)
    );
    assert_ne!(s.sidik, surat::sidik(id, 1, "sendiri", s.nominal, &s.isi));
    // Isi yang sama tidak membuat versi baru.
    let lagi = susun(&db, &t, id, NARASI, Penulis::Ai).await.unwrap();
    assert_eq!(lagi.id, s.id);

    let (kode, d) = kirim(&t, "GET", &format!("/api/kasus/{id}"), Value::Null).await;
    assert_eq!(kode, 200);
    assert_eq!(d["surat"]["id"], s.id.to_string());
    assert_eq!(d["surat"]["sidik"], hex(&s.sidik));
    assert_eq!(d["surat"]["isi"], s.isi);
    assert_eq!(d["surat"]["batas_tanggapan"], "2027-01-19");
}

#[sqlx::test]
async fn jalur_janji_tidak_mengutip_pasal_14(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1002").await;
    let s = susun(&db, &t, id, NARASI, Penulis::Templat).await.unwrap();
    assert!(!s.isi.contains("Pasal 14"), "{}", s.isi);
    // Sebagian klaim sudah cair, jadi yang disebut sisanya.
    assert!(s.isi.contains("sisa Rp4.050.250 belum masuk"), "{}", s.isi);
}

#[sqlx::test]
async fn dasar_pernyataan_penjual_disebut_jujur(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1002").await;
    sqlx::query(r#"UPDATE kasus SET jawaban = '{"belum_masuk":true}' WHERE id = $1"#)
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    let s = susun(&db, &t, id, NARASI, Penulis::Ai).await.unwrap();
    assert!(s.isi.contains("Menurut keterangan penjual"), "{}", s.isi);
    assert!(!s.isi.contains("Menurut laporan"), "{}", s.isi);
}

#[sqlx::test]
async fn sunting_membatalkan_izin(db: PgPool) {
    let t = toko(&db).await;
    let (id, v1) = siapkan(&db, &t, "SIM-1001").await;
    let (kode, b) = setujui(&t, id, &v1).await;
    assert_eq!(kode, 200, "{b}");

    let rute = format!("/api/kasus/{id}/surat");
    let narasi = "Mohon ditinjau kembali. Terima kasih.";
    let (kode, d) = kirim(&t, "POST", &rute, json!({ "narasi": narasi })).await;
    assert_eq!(kode, 200, "{d}");
    assert_eq!(d["status"], "siap");
    assert_eq!(d["surat"]["versi"], 2);
    assert_eq!(d["surat"]["ditulis_oleh"], "penjual");
    assert_eq!(hitung(&db, "persetujuan").await, 0);

    let (kode, b) = setujui(&t, id, &v1).await;
    assert_eq!((kode, &b["kode"]), (409, &json!("surat_berubah")));
    // Sidik versi baru dengan id versi lama juga ditolak.
    let campur = json!({ "surat_id": v1["surat_id"], "sidik": d["surat"]["sidik"] });
    assert_eq!(setujui(&t, id, &campur).await.1["kode"], "surat_berubah");
    assert_eq!(hitung(&db, "persetujuan").await, 0);
}

#[sqlx::test]
async fn kirim_tanpa_izin(db: PgPool) {
    let t = toko(&db).await;
    let (id, _) = siapkan(&db, &t, "SIM-1001").await;
    let h = alat_langsung(
        &db,
        &t.ruang,
        "kirim_surat",
        json!({ "kasus_id": id.to_string() }),
    )
    .await;
    assert_eq!(h["galat"], "menunggu_persetujuan", "{h}");
    let mut tx = db.begin().await.unwrap();
    let hasil = surat::kirim(&mut tx, &t.ruang, id, "platform_tiruan", simulasi::HARI_INI).await;
    assert!(matches!(hasil, Err(Galat::StatusTidakSah)));
    drop(tx);
    // Status disetujui tanpa baris izin pun tidak cukup.
    sqlx::query("UPDATE kasus SET status = 'disetujui' WHERE id = $1")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    let h = alat_langsung(
        &db,
        &t.ruang,
        "kirim_surat",
        json!({ "kasus_id": id.to_string() }),
    )
    .await;
    assert_eq!(h["galat"], "menunggu_persetujuan", "{h}");
    assert_eq!(hitung(&db, "kiriman").await, 0);
}

#[sqlx::test]
async fn tidak_ada_alat_yang_mengubah_izin(db: PgPool) {
    let t = toko(&db).await;
    let (disetujui, badan) = siapkan(&db, &t, "SIM-1001").await;
    let (siap, _) = siapkan(&db, &t, "SIM-1003").await;
    assert_eq!(setujui(&t, disetujui, &badan).await.0, 200);
    let izin = async || -> String {
        sqlx::query_scalar(
            "SELECT coalesce(json_agg(p ORDER BY p.id), '[]')::text FROM persetujuan p",
        )
        .fetch_one(&db)
        .await
        .unwrap()
    };
    let sebelum = izin().await;
    assert_ne!(sebelum, "[]");
    let keputusan: Uuid = sqlx::query_scalar(
        "SELECT id FROM keputusan WHERE ruang_id = $1 AND nomor_pesanan = 'SIM-1001'",
    )
    .bind(t.ruang.id)
    .fetch_one(&db)
    .await
    .unwrap();
    for (kasus, nomor) in [(siap, "SIM-1003"), (disetujui, "SIM-1001")] {
        for alat in DAFTAR {
            let argumen = match alat.nama {
                "buat_rencana" => json!({ "langkah": ["Cari", "Periksa", "Rangkum"] }),
                "lihat_pesanan" => json!({ "nomor": nomor }),
                "cari_pesan" => json!({ "nomor": nomor, "kata": null }),
                "cek_aturan" => json!({ "jenis": "banding_menang" }),
                "periksa_kasus" => json!({ "kasus_ids": [kasus.to_string()] }),
                "tafsirkan_pesan" => {
                    json!({ "keputusan_id": keputusan.to_string(), "jenis": "banding_ditolak", "alasan": "x" })
                }
                "minta_bukti" => {
                    json!({ "daftar": [{ "kasus_id": kasus.to_string(), "pertanyaan": "Ada foto?" }] })
                }
                "susun_surat" => {
                    json!({ "daftar": [{ "kasus_id": kasus.to_string(), "narasi": "Mohon ditinjau lagi." }] })
                }
                "kirim_surat" => json!({ "kasus_id": kasus.to_string() }),
                "selesai" => json!({ "ringkasan": "Selesai diperiksa." }),
                "lihat_petunjuk" => json!({}),
                lain => panic!("alat baru belum diuji: {lain}"),
            };
            alat_langsung(&db, &t.ruang, alat.nama, argumen).await;
            assert_eq!(izin().await, sebelum, "{} {nomor}", alat.nama);
        }
    }
    // Yang terkirim hanya yang berizin.
    assert_eq!(hitung(&db, "kiriman").await, 1);
    assert_eq!(status(&db, siap).await, "siap");
}

#[sqlx::test]
async fn tekan_setuju_dua_kali(db: PgPool) {
    let t = toko(&db).await;
    let (id, badan) = siapkan(&db, &t, "SIM-1001").await;
    // Kunci ruang ditahan sampai kedua permintaan antre, supaya keduanya benar-benar bersamaan.
    let mut palang = db.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM ruang WHERE id = $1 FOR UPDATE")
        .bind(t.ruang.id)
        .execute(&mut *palang)
        .await
        .unwrap();
    let lepas = async {
        for _ in 0..500 {
            let antre: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&db)
            .await
            .unwrap();
            if antre == 2 {
                palang.commit().await.unwrap();
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("dua permintaan tidak pernah antre bersamaan");
    };
    let (a, b, ()) = tokio::join!(setujui(&t, id, &badan), setujui(&t, id, &badan), lepas);
    let (menang, kalah) = if a.0 == 200 { (a, b) } else { (b, a) };
    assert_eq!(menang.0, 200, "{}", menang.1);
    assert_eq!((kalah.0, &kalah.1["kode"]), (409, &json!("sudah_terkirim")));
    lanjut(&t.k, &t.ruang, menang.1["jalan_id"].as_str().unwrap()).await;
    assert_eq!(hitung(&db, "kiriman").await, 1);
    assert_eq!(hitung(&db, "persetujuan").await, 1);
    // Sudah terkirim juga dijawab begitu, meski sidiknya salah.
    let asal = json!({ "surat_id": badan["surat_id"], "sidik": "00" });
    assert_eq!(setujui(&t, id, &asal).await.1["kode"], "sudah_terkirim");
}

async fn kredit(db: &PgPool, t: &Toko, nomor: &str, jumlah: i64) {
    sqlx::query(
        "INSERT INTO penyesuaian (ruang_id, laporan_id, nomor_pesanan, tanggal, tipe, jumlah, baris)
         SELECT $1, id, $2, '2026-12-27', 'Pengembalian ongkir retur', $3, 99 FROM laporan
         WHERE ruang_id = $1 AND jenis = 'penghasilan' ORDER BY sampai DESC LIMIT 1",
    )
    .bind(t.ruang.id)
    .bind(nomor)
    .bind(jumlah)
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test]
async fn putusan_berubah_sebelum_setuju(db: PgPool) {
    let t = toko(&db).await;
    let (id, badan) = siapkan(&db, &t, "SIM-1001").await;
    kredit(&db, &t, "SIM-1001", 1_953_000).await;
    let (kode, b) = setujui(&t, id, &badan).await;
    assert_eq!((kode, &b["kode"]), (409, &json!("status_tidak_sah")), "{b}");
    assert_eq!(status(&db, id).await, "tidak_ditagih");
    assert_eq!(hitung(&db, "persetujuan").await, 0);
    assert_eq!(hitung(&db, "jalan").await, 0);
}

#[sqlx::test]
async fn nominal_berubah_membuat_versi_baru(db: PgPool) {
    let t = toko(&db).await;
    let (id, badan) = siapkan(&db, &t, "SIM-1001").await;
    kredit(&db, &t, "SIM-1001", 953_000).await;
    let (kode, b) = setujui(&t, id, &badan).await;
    assert_eq!((kode, &b["kode"]), (409, &json!("surat_berubah")), "{b}");
    assert_eq!(hitung(&db, "persetujuan").await, 0);
    let (_, d) = kirim(&t, "GET", &format!("/api/kasus/{id}"), Value::Null).await;
    assert_eq!(d["surat"]["versi"], 2);
    assert_eq!(d["surat"]["nominal"], 1_000_000);
    assert_eq!(d["surat"]["narasi"], NARASI);
    let isi = d["surat"]["isi"].as_str().unwrap();
    assert!(isi.contains("sisa Rp1.000.000 belum dikembalikan"), "{isi}");
    let baru = json!({ "surat_id": d["surat"]["id"], "sidik": d["surat"]["sidik"] });
    assert_eq!(setujui(&t, id, &baru).await.0, 200);
}

#[sqlx::test]
async fn putusan_berubah_sebelum_kirim(db: PgPool) {
    let t = toko(&db).await;
    let (id, badan) = siapkan(&db, &t, "SIM-1001").await;
    let (_, b) = setujui(&t, id, &badan).await;
    kredit(&db, &t, "SIM-1001", 1_953_000).await;
    lanjut(&t.k, &t.ruang, b["jalan_id"].as_str().unwrap()).await;
    assert_eq!(hitung(&db, "kiriman").await, 0);
    assert_eq!(hitung(&db, "persetujuan").await, 0);
    assert_eq!(status(&db, id).await, "tidak_ditagih");
}

async fn disetujui_dan_dikirim(db: &PgPool, t: &Toko) -> (Uuid, String) {
    let (id, badan) = siapkan(db, t, "SIM-1001").await;
    let (kode, b) = setujui(t, id, &badan).await;
    assert_eq!(kode, 200, "{b}");
    let jalan = b["jalan_id"].as_str().unwrap().to_string();
    (id, jalan)
}

#[sqlx::test]
async fn batas_tanggapan(db: PgPool) {
    let t = toko(&db).await;
    let (id, jalan) = disetujui_dan_dikirim(&db, &t).await;
    lanjut(&t.k, &t.ruang, &jalan).await;
    let (tanggal, batas, cara): (String, String, String) =
        sqlx::query_as("SELECT tanggal::text, batas_tanggapan::text, cara FROM kiriman")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(
        (&*tanggal, &*batas, &*cara),
        ("2026-12-28", "2027-01-19", "platform_tiruan")
    );
    assert_eq!(status(&db, id).await, "terkirim");
    let (_, d) = kirim(&t, "GET", &format!("/api/kasus/{id}"), Value::Null).await;
    assert_eq!(d["surat"]["kiriman"]["batas_tanggapan"], "2027-01-19");
}

#[sqlx::test]
async fn kirim_terlihat_sebagai_langkah(db: PgPool) {
    let t = toko(&db).await;
    let (id, jalan) = disetujui_dan_dikirim(&db, &t).await;
    // AI menyala: jalan kirim tetap tidak boleh memanggilnya.
    let rekaman = Rekaman::default();
    let mut k = t.k.clone();
    k.otak = Arc::new(Otak::Rekaman(rekaman.clone()));
    lanjut(&k, &t.ruang, &jalan).await;
    assert!(rekaman.diterima().is_empty());
    assert_eq!(hitung(&db, "pemakaian_ai").await, 0);

    let (_, j) = kirim(&t, "GET", &format!("/api/jalan/{jalan}"), Value::Null).await;
    assert_eq!(
        (&j["jenis"], &j["status"]),
        (&json!("kirim"), &json!("selesai"))
    );
    let alat: Vec<&str> = j["langkah"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["alat"].as_str().unwrap())
        .collect();
    assert_eq!(alat, ["kirim_surat", "selesai"]);
    assert_eq!(j["langkah"][0]["judul"], "Mengirim surat SIM-1001");
    let pelaku: (String, String) = sqlx::query_as(
        "SELECT pelaku, ke FROM peristiwa WHERE kasus_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(pelaku, ("agen".into(), "terkirim".into()));
}

#[sqlx::test]
async fn kirim_sendiri_memakai_tanggal_penjual(db: PgPool) {
    let mut t = toko(&db).await;
    sqlx::query("UPDATE ruang SET mode = 'sendiri' WHERE id = $1")
        .bind(t.ruang.id)
        .execute(&db)
        .await
        .unwrap();
    t.ruang.mode = Mode::Sendiri;
    let (id, badan) = siapkan(&db, &t, "SIM-1001").await;
    assert_eq!(setujui(&t, id, &badan).await.1["kode"], "status_tidak_sah");
    // Surat disusun 1 Desember, supaya tanggal kirim uji tidak mendahuluinya.
    for sql in [
        "ALTER TABLE surat DISABLE TRIGGER USER",
        "UPDATE surat SET dibuat = '2026-12-01T03:00:00Z'",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
    }

    let rute = format!("/api/kasus/{id}/kirim-sendiri");
    let dengan = |tanggal: &str| {
        let mut b = badan.clone();
        b["tanggal"] = json!(tanggal);
        b
    };
    for salah in ["2026-12-29", "2026-11-30", "kemarin", ""] {
        let (kode, b) = kirim(&t, "POST", &rute, dengan(salah)).await;
        assert_eq!(
            (kode, &b["kode"]),
            (400, &json!("masukan_salah")),
            "{salah}"
        );
    }
    assert_eq!(hitung(&db, "persetujuan").await, 0);
    let (kode, d) = kirim(&t, "POST", &rute, dengan("2026-12-23")).await;
    assert_eq!(kode, 200, "{d}");
    assert_eq!(d["status"], "terkirim");
    assert_eq!(d["surat"]["kiriman"]["tanggal"], "2026-12-23");
    assert_eq!(d["surat"]["kiriman"]["cara"], "sendiri");
    // 24 dan 25 Desember libur.
    assert_eq!(d["surat"]["kiriman"]["batas_tanggapan"], "2027-01-18");
    let (kode, b) = kirim(&t, "POST", &rute, dengan("2026-12-23")).await;
    assert_eq!((kode, &b["kode"]), (409, &json!("sudah_terkirim")));
}

#[sqlx::test]
async fn kirim_sendiri_ditolak_di_toko_contoh(db: PgPool) {
    let t = toko(&db).await;
    let (id, mut badan) = siapkan(&db, &t, "SIM-1001").await;
    badan["tanggal"] = json!("2026-12-28");
    let rute = format!("/api/kasus/{id}/kirim-sendiri");
    let (_, b) = kirim(&t, "POST", &rute, badan).await;
    assert_eq!(b["kode"], "status_tidak_sah");
    assert_eq!(hitung(&db, "persetujuan").await, 0);
}

#[sqlx::test]
async fn setujui_saat_agen_berjalan(db: PgPool) {
    let t = toko(&db).await;
    let (id, badan) = siapkan(&db, &t, "SIM-1001").await;
    let jalan = putaran::mulai(&db, &t.ruang, JenisJalan::Periksa, "Periksa.")
        .await
        .unwrap();
    for sql in [
        "UPDATE jalan SET dikunci_sampai = now() + interval '1 minute'",
        // Di antara dua putaran karena menunggu kuota AI: masih berjalan.
        "UPDATE jalan SET dikunci_sampai = NULL, tunggu_sampai = now() + interval '1 minute'",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
        let (kode, b) = setujui(&t, id, &badan).await;
        assert_eq!(
            (kode, &b["kode"]),
            (409, &json!("agen_sedang_jalan")),
            "{sql}"
        );
    }
    assert_eq!(hitung(&db, "persetujuan").await, 0);
    assert_eq!(status(&db, id).await, "siap");
    let mut c = db.acquire().await.unwrap();
    let j = db::jalan::satu(&mut c, t.ruang.id, jalan).await.unwrap();
    assert_eq!(j.status, "jalan");
}

#[sqlx::test]
async fn kirim_yang_tertunda_tidak_terlantar(db: PgPool) {
    let t = toko(&db).await;
    let (lain, badan_lain) = siapkan(&db, &t, "SIM-1003").await;
    let (_, jalan) = disetujui_dan_dikirim(&db, &t).await;
    // Sebelum `lanjut`, jalan kirim tidak boleh digusur persetujuan atau pemeriksaan lain.
    let (_, b) = setujui(&t, lain, &badan_lain).await;
    assert_eq!(b["kode"], "agen_sedang_jalan");
    let periksa = putaran::mulai(&db, &t.ruang, JenisJalan::Periksa, "Periksa.").await;
    assert!(matches!(periksa, Err(Galat::AgenSedangJalan)));
    lanjut(&t.k, &t.ruang, &jalan).await;
    assert_eq!(hitung(&db, "kiriman").await, 1);
    assert_eq!(setujui(&t, lain, &badan_lain).await.0, 200);
}

#[sqlx::test]
async fn batal_setuju_dan_tutup_mencabut_izin(db: PgPool) {
    let t = toko(&db).await;
    let (id, badan) = siapkan(&db, &t, "SIM-1001").await;
    let rute = format!("/api/kasus/{id}/batal-setuju");
    let (_, b) = kirim(&t, "POST", &rute, Value::Null).await;
    assert_eq!(b["kode"], "status_tidak_sah");

    assert_eq!(setujui(&t, id, &badan).await.0, 200);
    let (kode, d) = kirim(&t, "POST", &rute, Value::Null).await;
    assert_eq!(kode, 200, "{d}");
    assert_eq!(d["status"], "siap");
    assert_eq!(hitung(&db, "persetujuan").await, 0);

    // Ditutup saat menunggu kirim lalu dibuka lagi: izin lama tidak hidup.
    assert_eq!(setujui(&t, id, &badan).await.0, 200);
    let tutup = format!("/api/kasus/{id}/tutup");
    let (kode, _) = kirim(&t, "POST", &tutup, json!({ "alasan": "batal" })).await;
    assert_eq!(kode, 200);
    assert_eq!(hitung(&db, "persetujuan").await, 0);
    let buka = format!("/api/kasus/{id}/buka");
    let (_, d) = kirim(&t, "POST", &buka, json!({ "alasan": "lagi" })).await;
    assert_eq!(d["status"], "siap");
    let (kode, b) = setujui(&t, id, &badan).await;
    assert_eq!(kode, 200, "{b}");
    lanjut(&t.k, &t.ruang, b["jalan_id"].as_str().unwrap()).await;
    let (_, b) = kirim(&t, "POST", &rute, Value::Null).await;
    assert_eq!(b["kode"], "sudah_terkirim");
}

#[sqlx::test]
async fn surat_lanjutan_sesudah_tanpa_jawaban(db: PgPool) {
    let t = toko(&db).await;
    let (id, jalan) = disetujui_dan_dikirim(&db, &t).await;
    lanjut(&t.k, &t.ruang, &jalan).await;
    let nanti = Toko {
        ruang: Ruang {
            hari_ini: "2027-01-20".parse().unwrap(),
            ..t.ruang
        },
        ..t
    };
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &nanti.ruang).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(status(&db, id).await, "tanpa_jawaban");
    let s = susun(&db, &nanti, id, NARASI, Penulis::Ai).await.unwrap();
    assert_eq!((s.versi, &*s.jenis), (2, "lanjutan"));
    assert!(s.isi.contains("28 Des 2026"), "{}", s.isi);
    assert_eq!(status(&db, id).await, "siap");
}

#[sqlx::test]
async fn surat_penjual_yang_sudah_terkirim_tidak_menahan_agen(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    let s = susun(&db, &t, id, NARASI, Penulis::Penjual).await.unwrap();
    let badan = json!({ "surat_id": s.id.to_string(), "sidik": hex(&s.sidik) });
    let (_, b) = setujui(&t, id, &badan).await;
    lanjut(&t.k, &t.ruang, b["jalan_id"].as_str().unwrap()).await;
    sqlx::query("UPDATE kasus SET status = 'tanpa_jawaban' WHERE id = $1")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    let surat = json!({ "daftar": [{ "kasus_id": id.to_string(), "narasi": NARASI }] });
    let h = alat_langsung(&db, &t.ruang, "susun_surat", surat).await;
    assert_eq!(h["disusun"], json!([id.to_string()]), "{h}");
}

#[sqlx::test]
async fn surat_ruang_lain_tidak_ada(db: PgPool) {
    let t = toko(&db).await;
    let lain = toko(&db).await;
    let (id, mut badan) = siapkan(&db, &t, "SIM-1001").await;
    badan["narasi"] = json!(NARASI);
    badan["tanggal"] = json!("2026-12-28");
    for rute in ["surat", "setujui", "batal-setuju", "kirim-sendiri"] {
        let rute = format!("/api/kasus/{id}/{rute}");
        let (kode, b) = kirim(&lain, "POST", &rute, badan.clone()).await;
        assert_eq!(kode, 404, "{rute} {b}");
    }
    assert_eq!(hitung(&db, "persetujuan").await, 0);
}

#[sqlx::test]
async fn alat_berkelompok_menolak_per_kasus(db: PgPool) {
    let t = toko(&db).await;
    let lain = toko(&db).await;
    let a = id_kasus(&db, &t, "SIM-1001").await.to_string();
    let b = id_kasus(&db, &t, "SIM-1003").await.to_string();
    let asing = id_kasus(&db, &lain, "SIM-1001").await.to_string();
    let h = alat_langsung(
        &db,
        &t.ruang,
        "periksa_kasus",
        json!({ "kasus_ids": [a, asing, "rusak", b] }),
    )
    .await;
    assert_eq!(h.get("galat"), None, "{h}");
    assert_eq!(h["kasus"].as_array().unwrap().len(), 2, "{h}");
    assert_eq!(h["ditolak"], json!([asing, "rusak"]));
    let tujuh = vec![a.clone(); 7];
    let h = alat_langsung(
        &db,
        &t.ruang,
        "periksa_kasus",
        json!({ "kasus_ids": tujuh }),
    )
    .await;
    assert!(h.get("galat").is_some(), "{h}");

    let surat = json!({ "daftar": [
        { "kasus_id": a, "narasi": NARASI },
        { "kasus_id": asing, "narasi": NARASI },
        { "kasus_id": b, "narasi": "Mohon dikembalikan lima puluh ribu." },
    ] });
    let h = alat_langsung(&db, &t.ruang, "susun_surat", surat).await;
    assert_eq!(h.get("galat"), None, "{h}");
    assert_eq!(h["disusun"], json!([a]));
    assert_eq!(h["ditolak"], json!([b]));
    assert_eq!(hitung(&db, "surat").await, 1);

    // Suntingan penjual tidak ditimpa agen.
    let milik = "Mohon ditinjau kembali.";
    let id = a.parse().unwrap();
    susun(&db, &t, id, milik, Penulis::Penjual).await.unwrap();
    let surat = json!({ "daftar": [{ "kasus_id": a, "narasi": NARASI }] });
    let h = alat_langsung(&db, &t.ruang, "susun_surat", surat).await;
    assert_eq!(h["rincian"][0]["galat"], "sudah_disunting_penjual", "{h}");
    assert_eq!(hitung(&db, "surat").await, 2);
}

fn panggil(n: usize, nama: &str, argumen: Value) -> Keluaran {
    let call_id = format!("call_{n}");
    Keluaran {
        item: vec![json!({ "role": "model", "parts": [{
            "functionCall": { "id": call_id, "name": nama, "args": argumen } }] })],
        teks: None,
        panggilan: Some(Panggilan {
            call_id,
            nama: nama.into(),
            argumen: argumen.to_string(),
        }),
        pakai: Pakai::default(),
    }
}

#[sqlx::test]
async fn narasi_ditolak_dua_kali_pakai_templat(db: PgPool) {
    let t = toko(&db).await;
    let a = id_kasus(&db, &t, "SIM-1001").await.to_string();
    let salah = json!({ "daftar": [{ "kasus_id": a, "narasi": "Kami pasti benar." }] });
    let mut k = t.k.clone();
    k.otak = Arc::new(Otak::Rekaman(Rekaman::new([
        panggil(
            1,
            "buat_rencana",
            json!({ "langkah": ["Cari", "Susun", "Rangkum"] }),
        ),
        panggil(2, "susun_surat", salah.clone()),
        panggil(3, "susun_surat", salah),
        panggil(4, "lihat_petunjuk", json!({})),
        panggil(5, "selesai", json!({ "ringkasan": "Surat sudah disusun." })),
    ])));
    let jalan = putaran::mulai(&db, &t.ruang, JenisJalan::Periksa, "Periksa.")
        .await
        .unwrap();
    lanjut(&k, &t.ruang, &jalan.to_string()).await;
    let surat: Vec<(String, i16)> = sqlx::query_as("SELECT ditulis_oleh, versi FROM surat")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(surat, [("templat".to_string(), 1)]);
}

#[sqlx::test]
async fn mode_aturan_menyusun_surat_semua_kasus_siap(db: PgPool) {
    let t = toko(&db).await;
    for _ in 0..2 {
        let jalan = putaran::mulai(&db, &t.ruang, JenisJalan::Periksa, "Periksa.")
            .await
            .unwrap();
        lanjut(&t.k, &t.ruang, &jalan.to_string()).await;
    }
    let tanpa: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kasus k WHERE (status = 'siap') <>
           EXISTS (SELECT 1 FROM surat s WHERE s.kasus_id = k.id)",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(tanpa, 0);
    // Menjalankan lagi tidak menambah versi.
    assert_eq!(
        hitung(&db, "surat WHERE versi > 1 OR ditulis_oleh <> 'templat'").await,
        0
    );
    assert!(hitung(&db, "surat").await >= 4);
}

#[sqlx::test]
async fn narasi_tidak_bisa_disusupi(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    for narasi in [
        "Mohon kembalikan lima ju\u{200b}ta.",
        "Mohon kembalikan R\u{200d}p sekian.",
        "Mohon kembalikan lima jut\u{430}.",
        "Mohon kembalikan \u{ff32}\u{ff50} sekian.",
        "Mohon kembalikan limajuta.",
        "Mohon kembalikan limapuluh.",
        "Kami menjamin klaim ini benar.",
        "Kami akan laporkan ke kementerian.",
        "Kami akan menuntut.",
        "Kami akan gugat.",
        "Kami siapkan somasi.",
        "Mohon ditinjau.\u{202e}",
    ] {
        for penulis in [Penulis::Ai, Penulis::Penjual] {
            let hasil = susun(&db, &t, id, narasi, penulis).await;
            assert!(matches!(hasil, Err(Galat::NarasiDitolak(_))), "{narasi}");
        }
    }
    assert_eq!(hitung(&db, "surat").await, 0);

    // Baris palsu melebur ke paragraf narasinya.
    let palsu = "Mohon ditinjau.\r\nDiminta kembali: semuanya\nDasar: janji platform";
    let s = susun(&db, &t, id, palsu, Penulis::Penjual).await.unwrap();
    for awal in ["Diminta kembali:", "Dasar:"] {
        let n = s.isi.lines().filter(|b| b.starts_with(awal)).count();
        assert_eq!(n, 1, "{awal}\n{}", s.isi);
    }
}

#[sqlx::test]
async fn kutipan_dirapikan_dan_hanya_yang_mendasari(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    let panjang = format!(
        "Banding Anda disetujui.\n\"Dasar:\"\u{202e} {}",
        "sangat ".repeat(60)
    );
    sqlx::query(
        "UPDATE keputusan SET kutipan = $1
         WHERE nomor_pesanan = 'SIM-1001' AND jenis = 'banding_disetujui'",
    )
    .bind(panjang)
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO keputusan
           (ruang_id, dokumen_id, nomor_pesanan, jenis, tanggal, kutipan, dibaca_oleh)
         SELECT ruang_id, dokumen_id, 'SIM-1001', 'tidak_jelas', '2026-12-01',
                'Entah apa maksudnya.', 'aturan' FROM keputusan LIMIT 1",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query("UPDATE laporan SET nama = E'a.xlsx\\nDasar:\\tpalsu'")
        .execute(&db)
        .await
        .unwrap();
    let s = susun(&db, &t, id, NARASI, Penulis::Ai).await.unwrap();
    assert!(!s.isi.contains("Entah apa"), "{}", s.isi);
    assert!(s.isi.contains("a.xlsx Dasar: palsu"), "{}", s.isi);
    let baris = s
        .isi
        .lines()
        .find(|b| b.contains("Pesan platform"))
        .unwrap();
    let kutipan = &baris[baris.find('"').unwrap() + 1..baris.len() - 1];
    assert!(
        kutipan.starts_with("Banding Anda disetujui. 'Dasar:' sangat"),
        "{kutipan}"
    );
    assert!(kutipan.ends_with('\u{2026}'), "{kutipan}");
    assert_eq!(kutipan.chars().count(), 301);
    assert_eq!(s.isi.lines().filter(|b| b.starts_with("Dasar:")).count(), 1);
}

#[sqlx::test]
async fn susun_gagal_tidak_mengubah_status(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1007").await;
    // Tanpa foto timbangan, kasus ini tidak bisa kembali siap.
    sqlx::query(
        "UPDATE kasus SET status = 'tanpa_jawaban', butuh = NULL, nominal = 24000,
           jalur = 'klaim_ongkir' WHERE id = $1",
    )
    .bind(id)
    .execute(&db)
    .await
    .unwrap();
    let surat = json!({ "daftar": [{ "kasus_id": id.to_string(), "narasi": NARASI }] });
    let h = alat_langsung(&db, &t.ruang, "susun_surat", surat).await;
    assert_eq!(h["rincian"][0]["galat"], "bukan_siap", "{h}");
    assert_eq!(status(&db, id).await, "tanpa_jawaban");
}

#[sqlx::test]
async fn surat_lanjutan_ongkir_lewat_tiga_puluh_hari(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1007").await;
    sqlx::query(
        "WITH f AS (INSERT INTO berkas (ruang_id, jenis, mime, isi)
           VALUES ($1, 'foto_timbangan', 'image/png', '\\x89') RETURNING id)
         INSERT INTO bukti (ruang_id, kasus_id, berkas_id) SELECT $1, $2, id FROM f",
    )
    .bind(t.ruang.id)
    .bind(id)
    .execute(&db)
    .await
    .unwrap();
    let (_, badan) = siapkan(&db, &t, "SIM-1007").await;
    let (kode, b) = setujui(&t, id, &badan).await;
    assert_eq!(kode, 200, "{b}");
    lanjut(&t.k, &t.ruang, b["jalan_id"].as_str().unwrap()).await;
    sqlx::query("UPDATE ruang SET hari_simulasi = '2027-01-20' WHERE id = $1")
        .bind(t.ruang.id)
        .execute(&db)
        .await
        .unwrap();
    let nanti = Ruang {
        hari_ini: "2027-01-20".parse().unwrap(),
        ..t.ruang
    };
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &nanti).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(status(&db, id).await, "tanpa_jawaban");

    let rute = format!("/api/kasus/{id}/surat");
    let (kode, d) = kirim(&t, "POST", &rute, json!({ "narasi": NARASI })).await;
    assert_eq!(kode, 200, "{d}");
    assert_eq!(
        (&d["status"], &d["surat"]["jenis"]),
        (&json!("siap"), &json!("lanjutan"))
    );
}

/// Balasan lama di hari yang sama tidak boleh menjawab kiriman yang baru.
async fn kirim_ulang_hari_sama(db: &PgPool, arti: &str, rute: &str, badan: Value) {
    let t = toko(db).await;
    let (id, jalan) = disetujui_dan_dikirim(db, &t).await;
    lanjut(&t.k, &t.ruang, &jalan).await;
    // Balasan adalah dokumen baru; koreksinya baris keputusan lain atas dokumen yang sama.
    let dokumen: Uuid = sqlx::query_scalar(
        "INSERT INTO dokumen (ruang_id, asal, teks, tanggal)
         VALUES ($1, 'tempel', 'Balasan.', '2026-12-28') RETURNING id",
    )
    .bind(t.ruang.id)
    .fetch_one(db)
    .await
    .unwrap();
    let catat = || {
        sqlx::query(
            "INSERT INTO keputusan
               (ruang_id, dokumen_id, nomor_pesanan, jenis, tanggal, kutipan, dibaca_oleh)
             VALUES ($1, $2, 'SIM-1001', $3, '2026-12-28', 'Balasan.', 'aturan')",
        )
        .bind(t.ruang.id)
        .bind(dokumen)
        .bind(arti)
        .execute(db)
    };
    catat().await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &t.ruang).await.unwrap();
    tx.commit().await.unwrap();
    assert_ne!(status(db, id).await, "terkirim");
    let (kode, d) = kirim(&t, "POST", &format!("/api/kasus/{id}/{rute}"), badan).await;
    assert_eq!(kode, 200, "{d}");
    let (_, b) = siapkan(db, &t, "SIM-1001").await;
    let (kode, b) = setujui(&t, id, &b).await;
    assert_eq!(kode, 200, "{b}");
    lanjut(&t.k, &t.ruang, b["jalan_id"].as_str().unwrap()).await;
    assert_eq!(hitung(db, "kiriman").await, 2);
    // Koreksi atas balasan lama sesudah kirim ulang bukan jawaban kiriman baru.
    sqlx::query("UPDATE keputusan SET aktif = false WHERE dokumen_id = $1")
        .bind(dokumen)
        .execute(db)
        .await
        .unwrap();
    catat().await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &t.ruang).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(status(db, id).await, "terkirim");
}

#[sqlx::test]
async fn balasan_lama_tidak_menolak_kiriman_baru(db: PgPool) {
    kirim_ulang_hari_sama(&db, "keberatan_ditolak", "ajukan-lagi", Value::Null).await;
}

#[sqlx::test]
async fn permintaan_bukti_lama_tidak_menahan_kiriman_baru(db: PgPool) {
    let badan = json!({ "bukti_dilampirkan": true });
    kirim_ulang_hari_sama(&db, "minta_bukti", "jawab", badan).await;
}

#[sqlx::test]
async fn isi_berubah_sebelum_kirim_mencabut_izin(db: PgPool) {
    let t = toko(&db).await;
    let (id, jalan) = disetujui_dan_dikirim(&db, &t).await;
    sqlx::query("UPDATE laporan SET nama = 'lain.xlsx'")
        .execute(&db)
        .await
        .unwrap();
    lanjut(&t.k, &t.ruang, &jalan).await;
    assert_eq!(hitung(&db, "kiriman").await, 0);
    assert_eq!(hitung(&db, "persetujuan").await, 0);
    assert_eq!(status(&db, id).await, "siap");
    let (_, d) = kirim(&t, "GET", &format!("/api/kasus/{id}"), Value::Null).await;
    assert_eq!(d["surat"]["versi"], 2, "{d}");
}

#[sqlx::test]
async fn jalan_kirim_terikat_ke_kasusnya(db: PgPool) {
    let t = toko(&db).await;
    let (lain, _) = siapkan(&db, &t, "SIM-1003").await;
    let (id, jalan) = disetujui_dan_dikirim(&db, &t).await;
    // Kasus lain yang juga berizin dan lebih tua: bukan urusan jalan ini.
    for sql in [
        "INSERT INTO persetujuan (ruang_id, surat_id, sidik)
         SELECT ruang_id, id, sidik FROM surat WHERE kasus_id = $1",
        "UPDATE kasus SET status = 'disetujui', dibuat = dibuat - interval '1 day' WHERE id = $1",
    ] {
        sqlx::query(sql).bind(lain).execute(&db).await.unwrap();
    }
    lanjut(&t.k, &t.ruang, &jalan).await;
    assert_eq!(status(&db, id).await, "terkirim");
    assert_eq!(status(&db, lain).await, "disetujui");
}

#[sqlx::test]
async fn batal_setuju_lawan_kirim(db: PgPool) {
    let t = toko(&db).await;
    let (id, jalan) = disetujui_dan_dikirim(&db, &t).await;
    let mut penahan = db.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM ruang FOR UPDATE")
        .execute(&mut *penahan)
        .await
        .unwrap();
    let rute = format!("/api/kasus/{id}/batal-setuju");
    let lepas = async {
        // Keduanya sudah antre di kunci ruang sebelum dilepas.
        let antre = "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'";
        for _ in 0..200 {
            let n: i64 = sqlx::query_scalar(antre).fetch_one(&db).await.unwrap();
            if n >= 2 {
                penahan.commit().await.unwrap();
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("dua permintaan tidak pernah antre di kunci ruang");
    };
    let ((kode, b), (), ()) = tokio::join!(
        kirim(&t, "POST", &rute, Value::Null),
        lanjut(&t.k, &t.ruang, &jalan),
        lepas
    );
    let terkirim = hitung(&db, "kiriman").await;
    if terkirim == 1 {
        assert_eq!((kode, &b["kode"]), (409, &json!("sudah_terkirim")));
        assert_eq!(status(&db, id).await, "terkirim");
    } else {
        assert_eq!(kode, 200, "{b}");
        assert_eq!(status(&db, id).await, "siap");
        assert_eq!(hitung(&db, "persetujuan").await, 0);
    }
}

/// Kasus yang keluar dari `siap` di antara dua langkah tidak boleh menggeser antrean.
#[sqlx::test]
async fn templat_bertahap_tidak_melompati_kasus(db: PgPool) {
    let t = toko(&db).await;
    ruang_besar(&db, &t).await;
    for sql in [
        "CREATE FUNCTION tutup_satu() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
           IF NEW.alat = 'susun_surat' AND NOT EXISTS (SELECT 1 FROM langkah
               WHERE jalan_id = NEW.jalan_id AND alat = 'susun_surat') THEN
             UPDATE kasus SET status = 'ditutup' WHERE id = (SELECT k.id FROM kasus k
               JOIN surat s ON s.kasus_id = k.id WHERE k.status = 'siap'
               ORDER BY k.dibuat, k.id LIMIT 1);
           END IF;
           RETURN NEW; END $$",
        "CREATE TRIGGER tutup_satu BEFORE INSERT ON langkah
         FOR EACH ROW EXECUTE FUNCTION tutup_satu()",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
    }
    let jalan = putaran::mulai(&db, &t.ruang, JenisJalan::Periksa, "Periksa.")
        .await
        .unwrap();
    for _ in 0..5 {
        lanjut(&t.k, &t.ruang, &jalan.to_string()).await;
    }
    let tanpa: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kasus k WHERE status = 'siap'
           AND NOT EXISTS (SELECT 1 FROM surat s WHERE s.kasus_id = k.id)",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(tanpa, 0);
}

async fn ruang_besar(db: &PgPool, t: &Toko) {
    for sql in [
        "INSERT INTO pesanan (ruang_id, nomor, status, dibuat_pada)
         SELECT $1, 'BESAR-' || lpad(n::text, 5, '0'),
                CASE WHEN n <= 220 THEN 'Batal' ELSE 'Selesai' END, '2026-12-01'
         FROM generate_series(1, 2000) n",
        "INSERT INTO komponen
           (ruang_id, laporan_id, pesanan_id, nama, jumlah, dilepas_pada, sheet, baris)
         SELECT $1, l.id, p.id, 'Biaya Administrasi', -1000, '2026-12-05', 'Income',
                (row_number() OVER ())::int + 1000
         FROM pesanan p, (SELECT id FROM laporan WHERE ruang_id = $1
                          AND jenis = 'penghasilan' LIMIT 1) l
         WHERE p.ruang_id = $1 AND p.nomor LIKE 'BESAR-%'",
    ] {
        sqlx::query(sql).bind(t.ruang.id).execute(db).await.unwrap();
    }
}

#[sqlx::test]
async fn templat_ruang_besar_bertahap(db: PgPool) {
    let t = toko(&db).await;
    ruang_besar(&db, &t).await;
    let jalan = putaran::mulai(&db, &t.ruang, JenisJalan::Periksa, "Periksa.")
        .await
        .unwrap();
    let mulai = std::time::Instant::now();
    let mut lama_surat = Vec::new();
    loop {
        let aliran = putaran::lanjut(&t.k, &t.ruang, jalan).await.unwrap();
        let mut aliran = std::pin::pin!(aliran);
        let (mut selesai, mut sebelum) = (false, std::time::Instant::now());
        while let Some(p) = aliran.next().await {
            match p {
                putaran::Peristiwa::Langkah(l) if l["alat"] == "susun_surat" => {
                    lama_surat.push(sebelum.elapsed());
                }
                putaran::Peristiwa::Selesai => selesai = true,
                putaran::Peristiwa::Galat(e) => panic!("{e:?}"),
                _ => {}
            }
            sebelum = std::time::Instant::now();
        }
        if selesai {
            break;
        }
    }
    let siap: i64 = sqlx::query_scalar("SELECT count(*) FROM kasus WHERE status = 'siap'")
        .fetch_one(&db)
        .await
        .unwrap();
    println!(
        "siap {siap}, total {:?}, susun_surat {lama_surat:?}",
        mulai.elapsed()
    );
    assert!(siap >= 200);
    assert_eq!(hitung(&db, "surat").await, siap);
    assert_eq!(lama_surat.len() as i64, (siap + 49) / 50);
}
