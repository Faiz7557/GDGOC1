mod bersama;
#[path = "bersama/xlsx.rs"]
#[allow(dead_code)]
mod xlsx;

use axum::{Router, body::Body, http::Request};
use bersama::{keadaan, minta_lengkap};
use penagih_hak::{
    Keadaan,
    agen::baca::baca_aturan,
    aplikasi,
    aturan::{Jenis, JenisKeputusan, dugaan},
    db,
    galat::Galat,
    kasus::{self, Pelaku, Status},
    rute::ruang::{Mode, Ruang},
    uang::Rupiah,
};
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool};
use std::time::Instant;
use tower::ServiceExt;
use uuid::Uuid;
use xlsx::*;

const HOST: (&str, &str) = ("host", "app.test");
const ASAL: (&str, &str) = ("origin", "https://app.test");
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-uji";

async fn ruang_baru(app: &Router) -> String {
    let (kode, header, _) = minta_lengkap(app.clone(), "GET", "/api/ruang", &[], "").await;
    assert_eq!(kode, 200);
    let cookie = header["set-cookie"].to_str().unwrap();
    cookie.split(';').next().unwrap().to_string()
}

async fn kirim(app: &Router, cookie: &str, metode: &str, rute: &str, badan: &str) -> (u16, Value) {
    let header = [HOST, ASAL, ("cookie", cookie)];
    let (kode, _, badan) = minta_lengkap(app.clone(), metode, rute, &header, badan).await;
    (kode, badan)
}

async fn contoh(db: &PgPool) -> (Router, String) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (kode, badan) = kirim(&app, &cookie, "POST", "/api/ruang/contoh", "").await;
    assert_eq!(kode, 200, "{badan}");
    (app, cookie)
}

async fn ringkasan(app: &Router, cookie: &str) -> Value {
    let (kode, badan) = kirim(app, cookie, "GET", "/api/ruang", "").await;
    assert_eq!(kode, 200, "{badan}");
    badan
}

fn cari<'a>(ringkasan: &'a Value, nomor: Option<&str>) -> &'a Value {
    let kasus = ringkasan["kasus"].as_array().unwrap();
    let ketemu = kasus.iter().find(|k| k["nomor_pesanan"].as_str() == nomor);
    ketemu.unwrap_or_else(|| panic!("tanpa kasus {nomor:?}: {ringkasan}"))
}

async fn id_kasus(app: &Router, cookie: &str, nomor: &str) -> String {
    let r = ringkasan(app, cookie).await;
    cari(&r, Some(nomor))["id"].as_str().unwrap().to_string()
}

async fn lihat(app: &Router, cookie: &str, id: &str) -> Value {
    let (kode, badan) = kirim(app, cookie, "GET", &format!("/api/kasus/{id}"), "").await;
    assert_eq!(kode, 200, "{badan}");
    badan
}

async fn ubah(app: &Router, cookie: &str, id: &str, aksi: &str, badan: Value) -> (u16, Value) {
    let rute = format!("/api/kasus/{id}/{aksi}");
    kirim(app, cookie, "POST", &rute, &badan.to_string()).await
}

async fn unggah_foto(
    app: &Router,
    cookie: &str,
    id: &str,
    jenis: &str,
    isi: &[u8],
) -> (u16, Value) {
    let mut badan = format!(
        "--BATAS\r\nContent-Disposition: form-data; name=\"jenis\"\r\n\r\n{jenis}\r\n\
         --BATAS\r\nContent-Disposition: form-data; name=\"berkas\"; filename=\"a.jpg\"\r\n\
         Content-Type: image/jpeg\r\n\r\n"
    )
    .into_bytes();
    badan.extend_from_slice(isi);
    badan.extend_from_slice(b"\r\n--BATAS--\r\n");
    let permintaan = Request::builder()
        .method("POST")
        .uri(format!("/api/kasus/{id}/foto"))
        .header(HOST.0, HOST.1)
        .header(ASAL.0, ASAL.1)
        .header("cookie", cookie)
        .header("content-type", "multipart/form-data; boundary=BATAS")
        .body(Body::from(badan))
        .unwrap();
    let balasan = app.clone().oneshot(permintaan).await.unwrap();
    let kode = balasan.status().as_u16();
    let badan = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    (kode, serde_json::from_slice(&badan).unwrap_or(Value::Null))
}

async fn unggah_laporan(app: &Router, cookie: &str, berkas: &[u8]) -> (u16, Value) {
    let mut badan =
        b"--BATAS\r\nContent-Disposition: form-data; name=\"berkas\"; filename=\"a.xlsx\"\r\n\r\n"
            .to_vec();
    badan.extend_from_slice(berkas);
    badan.extend_from_slice(b"\r\n--BATAS--\r\n");
    let permintaan = Request::builder()
        .method("POST")
        .uri("/api/laporan")
        .header(HOST.0, HOST.1)
        .header(ASAL.0, ASAL.1)
        .header("cookie", cookie)
        .header("content-type", "multipart/form-data; boundary=BATAS")
        .body(Body::from(badan))
        .unwrap();
    let balasan = app.clone().oneshot(permintaan).await.unwrap();
    let kode = balasan.status().as_u16();
    let badan = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    (kode, serde_json::from_slice(&badan).unwrap_or(Value::Null))
}

async fn angka(db: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(sql.to_string()))
        .fetch_one(db)
        .await
        .unwrap()
}

async fn jalankan(db: &PgPool, sql: &str) {
    sqlx::query(AssertSqlSafe(sql.to_string()))
        .execute(db)
        .await
        .unwrap();
}

async fn ruang_tunggal(db: &PgPool) -> Ruang {
    let id: Uuid = sqlx::query_scalar("SELECT id FROM ruang")
        .fetch_one(db)
        .await
        .unwrap();
    Ruang {
        id,
        mode: Mode::Contoh,
        hari_ini: "2026-12-28".parse().unwrap(),
    }
}

async fn sinkron(db: &PgPool, ruang: &Ruang) -> usize {
    let mut tx = db.begin().await.unwrap();
    db::laporan::kunci(&mut tx, ruang.id).await.unwrap();
    let n = kasus::sinkron(&mut tx, ruang).await.unwrap().len();
    tx.commit().await.unwrap();
    n
}

#[test]
fn perpindahan_sesuai_app_flow() {
    use Status::*;
    const URUTAN: [Status; 11] = [
        Ditahan,
        Menunggu,
        TidakDitagih,
        Siap,
        Disetujui,
        Terkirim,
        TanpaJawaban,
        Dijanjikan,
        DitolakPlatform,
        Kembali,
        Ditutup,
    ];
    // Baris = dari, kolom = ke, urutan sama dengan URUTAN. y: siapa saja, p: hanya penjual.
    // Kolom terakhir (ke ditutup) selalu penjual saja, kecuali dari kembali.
    const TABEL: [&str; 11] = [
        "- y y y - - - - - - p", // ditahan
        "y - y y - - - - - y p", // menunggu
        "y y - y - - - - - - p", // tidak_ditagih
        "y y y - p p - - - - p", // siap
        "- - - y - y - - - - p", // disetujui
        "y - - - - - y y y y p", // terkirim
        "- - - y - - - y y y p", // tanpa_jawaban
        "- - - y - - - - - y p", // dijanjikan
        "- - - p - - - - - - p", // ditolak_platform
        "- - - - - - - - - - -", // kembali
        "p - - - - - - - - - -", // ditutup
    ];
    for (dari, baris) in URUTAN.into_iter().zip(TABEL) {
        for (ke, sel) in URUTAN.into_iter().zip(baris.split(' ')) {
            for pelaku in [Pelaku::Agen, Pelaku::Penjual, Pelaku::Sistem] {
                let harapan = sel == "y" || (sel == "p" && pelaku == Pelaku::Penjual);
                assert_eq!(
                    dari.boleh_ke(ke, pelaku),
                    harapan,
                    "{dari:?} -> {ke:?} oleh {pelaku:?}"
                );
            }
        }
    }
}

#[test]
fn baca_pesan_dengan_pola() {
    use JenisKeputusan::*;
    let t = "2026-12-08".parse().unwrap();
    let satu = |teks: &str| {
        let mut e = baca_aturan(teks, t, &Default::default());
        assert_eq!(e.len(), 1, "{teks}: {e:?}");
        e.remove(0)
    };
    let e = satu(
        "Klaim paket hilang SIM-1002 disetujui sebesar Rp4.264.650. Dana masuk dalam 3-7 hari kerja.",
    );
    assert_eq!(e.jenis, KlaimDisetujui);
    assert_eq!(e.nomor_pesanan.as_deref(), Some("SIM-1002"));
    assert_eq!(e.nominal, Some(Rupiah(4_264_650)));
    assert_eq!(e.janji_hari_kerja, Some(7));
    assert_eq!(e.janji_sampai, Some("2026-12-17".parse().unwrap()));
    assert_eq!(
        e.kutipan,
        "Klaim paket hilang SIM-1002 disetujui sebesar Rp4.264.650."
    );
    for (teks, jenis) in [
        // Klaim pembeli yang ditolak tidak membatalkan banding yang disetujui.
        (
            "Banding Anda untuk SIM-1001 disetujui. Klaim pembeli ditolak dan ongkir retur tidak dibebankan kepada Penjual.",
            BandingDisetujui,
        ),
        ("Banding No. SIM-1001 ditolak.", BandingDitolak),
        (
            "Laporan SIM-1010 sudah kami teruskan ke tim terkait.",
            BukanKeputusan,
        ),
        ("Banding SIM-1001 sedang ditinjau.", BukanKeputusan),
        ("Kami berpihak kepada toko Anda soal SIM-1008.", TidakJelas),
        ("Banding SIM-1001 belum disetujui.", TidakJelas),
        ("Jika banding SIM-1001 disetujui, dana masuk.", TidakJelas),
        (
            "Banding SIM-1001 disetujui. Banding SIM-1001 ditolak.",
            TidakJelas,
        ),
        ("Klaim pembeli untuk SIM-1001 disetujui.", TidakJelas),
    ] {
        let e = satu(teks);
        assert_eq!(e.jenis, jenis, "{teks}");
        assert!(teks.contains(&e.kutipan), "{teks}: {}", e.kutipan);
    }
    let dua = baca_aturan(
        "Banding SIM-1001 disetujui. Banding UJI-2002 ditolak.",
        t,
        &Default::default(),
    );
    let hasil: Vec<_> = dua
        .iter()
        .map(|e| (e.nomor_pesanan.as_deref().unwrap(), e.jenis))
        .collect();
    assert_eq!(
        hasil,
        [("SIM-1001", BandingDisetujui), ("UJI-2002", BandingDitolak)]
    );
    assert_eq!(satu("Banding Anda disetujui.").nomor_pesanan, None);
}

#[sqlx::test]
async fn toko_contoh_mode_aturan(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(r["mode_ai"], false);
    let daftar = r["kasus"].as_array().unwrap();
    for k in daftar {
        println!(
            "{} {} {} {} {} {} {}",
            k["nomor_pesanan"],
            k["jenis"],
            k["status"],
            k["nominal"],
            k["butuh"],
            k["alasan"],
            k["tenggat"]
        );
    }
    assert_eq!(daftar.len(), 13);
    let null = Value::Null;
    for (nomor, jenis, status, nominal, rincian) in [
        (
            Some("SIM-1001"),
            "banding_menang",
            "siap",
            Some(1_953_000),
            "keberatan_pasal_14",
        ),
        (
            Some("SIM-1002"),
            "klaim_belum_cair",
            "siap",
            Some(4_050_250),
            "tagih_janji",
        ),
        (
            Some("SIM-1003"),
            "pesanan_gagal",
            "siap",
            Some(41_250),
            "keberatan_pasal_14",
        ),
        (
            Some("SIM-1004"),
            "pesanan_gagal",
            "tidak_ditagih",
            None,
            "sudah_dikembalikan",
        ),
        (
            Some("SIM-1005"),
            "banding_menang",
            "tidak_ditagih",
            None,
            "banding_kalah",
        ),
        (
            Some("SIM-1006"),
            "banding_menang",
            "tidak_ditagih",
            None,
            "keputusan_dibatalkan",
        ),
        (
            Some("SIM-1007"),
            "selisih_ongkir",
            "ditahan",
            Some(24_000),
            "foto_timbangan",
        ),
        (
            Some("SIM-1008"),
            "banding_menang",
            "ditahan",
            Some(28_500),
            "arti_pesan",
        ),
        (
            Some("SIM-1009"),
            "selisih_ongkir",
            "ditahan",
            Some(45_000),
            "pilihan_lewat_tenggat",
        ),
        (
            Some("SIM-1010"),
            "banding_menang",
            "ditahan",
            Some(19_000),
            "keputusan",
        ),
        (
            Some("SIM-1011"),
            "pesanan_gagal",
            "tidak_ditagih",
            None,
            "pengembalian_sebagian",
        ),
        (None, "pph_agustus", "siap", Some(15_000), "tagih_janji"),
        (
            Some("SIM-1015"),
            "klaim_belum_cair",
            "menunggu",
            Some(320_000),
            "",
        ),
    ] {
        let k = cari(&r, nomor);
        assert_eq!(k["jenis"], jenis, "{nomor:?}");
        assert_eq!(k["status"], status, "{nomor:?}");
        assert_eq!(k["nominal"].as_i64(), nominal, "{nomor:?}");
        let isi = match status {
            "siap" => &k["jalur"],
            "ditahan" => &k["butuh"],
            "tidak_ditagih" => &k["alasan"],
            _ => &null,
        };
        assert_eq!(isi.as_str().unwrap_or(""), rincian, "{nomor:?}");
    }
    assert_eq!(cari(&r, Some("SIM-1007"))["tenggat"], "2027-01-01");
    assert_eq!(cari(&r, Some("SIM-1015"))["janji_sampai"], "2027-01-06");
    assert_eq!(
        r["angka"],
        json!({ "bisa_ditagih": 6_059_500, "sedang_ditagih": 0, "kembali": 0, "butuh_jawaban": 4 })
    );
    assert_eq!(
        r["jumlah_pesanan"],
        angka(&db, "SELECT count(*) FROM pesanan").await
    );
    // Tenggat terdekat dulu, lalu rupiah terbesar.
    let urut: Vec<_> = daftar.iter().map(|k| &k["nomor_pesanan"]).collect();
    assert_eq!(
        urut[..3],
        [&json!("SIM-1007"), &json!("SIM-1002"), &json!("SIM-1001")]
    );

    let k = lihat(
        &app,
        &cookie,
        cari(&r, Some("SIM-1001"))["id"].as_str().unwrap(),
    )
    .await;
    let bukti = k["bukti"].as_array().unwrap();
    let baris = bukti.iter().find(|b| b["jenis"] == "laporan").unwrap();
    assert_eq!(baris["sheet"], "Income");
    assert_eq!(baris["kolom"], "Ongkos Kirim Pengembalian Barang");
    assert_eq!(baris["rupiah"], -1_953_000);
    assert!(baris["baris"].as_i64().unwrap() > 1);
    let pesan = bukti.iter().find(|b| b["jenis"] == "pesan").unwrap();
    assert_eq!(pesan["tanggal"], "2026-12-15");
    assert_eq!(pesan["kutipan"], "Banding Anda untuk SIM-1001 disetujui.");
    assert_eq!(k["dasar"]["sumber"], "Permendag 19/2026 Pasal 14");
    assert_eq!(k["dasar"]["dicek"], "2026-12-26");
    assert!(k["dasar"]["tautan"].is_string());
    assert_eq!(k["pertanyaan"], Value::Null);
    assert_eq!(k["riwayat"][0]["ke"], "siap");

    for (nomor, teks, kutipan) in [
        (
            "SIM-1007",
            "Unggah foto paket di atas timbangan sebelum 1 Jan 2027.",
            "",
        ),
        (
            "SIM-1008",
            "Apa arti pesan ini?",
            "Untuk kasus SIM-1008 kami berpihak kepada toko Anda.",
        ),
        (
            "SIM-1009",
            "Batas klaim 30 hari sudah lewat 16 hari. Tetap ajukan keberatan tertulis?",
            "",
        ),
        (
            "SIM-1010",
            "Apakah ada pesan yang menyatakan hasil banding SIM-1010?",
            "",
        ),
    ] {
        let k = lihat(&app, &cookie, cari(&r, Some(nomor))["id"].as_str().unwrap()).await;
        assert_eq!(k["pertanyaan"]["teks"], teks, "{nomor}");
        let dapat = k["pertanyaan"]["kutipan"].as_str().unwrap_or("");
        assert!(dapat.contains(kutipan), "{nomor}: {dapat}");
    }
}

#[sqlx::test]
async fn sinkron_dua_kali_sama(db: PgPool) {
    let (_app, _cookie) = contoh(&db).await;
    let ruang = ruang_tunggal(&db).await;
    const PERISTIWA: &str = "SELECT count(*) FROM peristiwa";
    const BUKTI: &str = "SELECT coalesce(max(id), 0) FROM bukti";
    let (peristiwa, bukti) = (angka(&db, PERISTIWA).await, angka(&db, BUKTI).await);
    assert_eq!(peristiwa, 13);
    assert_eq!(sinkron(&db, &ruang).await, 0);
    assert_eq!(angka(&db, PERISTIWA).await, peristiwa);
    assert_eq!(angka(&db, BUKTI).await, bukti);

    let pesanan: Uuid = sqlx::query_scalar("SELECT id FROM pesanan WHERE nomor = 'SIM-1007'")
        .fetch_one(&db)
        .await
        .unwrap();
    let mut tx = db.begin().await.unwrap();
    let data = db::kasus::data_pesanan(&mut tx, ruang.id, pesanan)
        .await
        .unwrap();
    assert_eq!(dugaan(&data), [Jenis::SelisihOngkir]);
    let lain = db::kasus::data_pesanan(&mut tx, Uuid::nil(), pesanan).await;
    assert!(lain.is_err());
}

#[sqlx::test]
async fn foto_mengubah_1007_jadi_siap(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1007").await;
    let (kode, k) = unggah_foto(&app, &cookie, &id, "foto_timbangan", PNG).await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "siap");
    assert_eq!(k["nominal"], 24_000);
    assert_eq!(k["jalur"], "klaim_ongkir");
    assert_eq!(k["tenggat"], "2027-01-01");
    let foto = k["bukti"].as_array().unwrap();
    let foto = foto.iter().find(|b| b["jenis"] == "foto").unwrap();
    let permintaan = Request::builder()
        .uri(format!(
            "/api/berkas/{}",
            foto["berkas_id"].as_str().unwrap()
        ))
        .header("cookie", &cookie)
        .body(Body::empty())
        .unwrap();
    let balasan = app.clone().oneshot(permintaan).await.unwrap();
    assert_eq!(balasan.status(), 200);
    let h = balasan.headers();
    // Diambil dari isi, bukan dari Content-Type kiriman.
    assert_eq!(h["content-type"], "image/png");
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["content-disposition"], "inline");
    assert_eq!(h["cache-control"], "private, no-store");
    let isi = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(&isi[..], PNG);
}

#[sqlx::test]
async fn foto_dibatasi(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1007").await;
    let foto = |jenis: &'static str, isi: Vec<u8>| {
        let (app, cookie, id) = (&app, &cookie, &id);
        async move { unggah_foto(app, cookie, id, jenis, &isi).await }
    };
    for (jenis, isi) in [
        ("lainnya", b"<svg onload=alert(1)>".to_vec()),
        ("lainnya", vec![]),
        ("lain", PNG.to_vec()),
    ] {
        let (kode, badan) = foto(jenis, isi).await;
        assert_eq!(kode, 400, "{badan}");
    }
    let mut besar = PNG.to_vec();
    besar.resize(1024 * 1024 + 1, 0);
    assert_eq!(foto("lainnya", besar.clone()).await.0, 413);
    besar.truncate(1024 * 1024);
    assert_eq!(foto("lainnya", besar).await.0, 200);
    for isi in [&b"\xff\xd8\xff\xe0"[..], b"RIFF\x04\0\0\0WEBPVP8 "] {
        assert_eq!(foto("lainnya", isi.to_vec()).await.0, 200);
    }
    for _ in 3..10 {
        assert_eq!(foto("lainnya", PNG.to_vec()).await.0, 200);
    }
    let (kode, badan) = foto("lainnya", PNG.to_vec()).await;
    assert_eq!(kode, 413, "{badan}");
    assert_eq!(angka(&db, "SELECT count(*) FROM berkas").await, 10);
    // Foto timbangan hanya untuk selisih ongkir.
    let lain = id_kasus(&app, &cookie, "SIM-1010").await;
    let (kode, badan) = unggah_foto(&app, &cookie, &lain, "foto_timbangan", PNG).await;
    assert_eq!(kode, 409, "{badan}");
}

#[sqlx::test]
async fn setuju_lewat_tenggat_1009(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1009").await;
    let (kode, k) = ubah(&app, &cookie, &id, "jawab", json!({ "tetap_ajukan": true })).await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "siap");
    assert_eq!(k["jalur"], "keberatan_pasal_14");
    assert_eq!(k["nominal"], 45_000);
    assert_eq!(
        ringkasan(&app, &cookie).await["angka"]["bisa_ditagih"],
        6_104_500
    );
}

#[sqlx::test]
async fn jawaban_yang_tidak_ditanyakan_ditolak(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1009").await;
    for badan in [
        json!({ "angka_benar": true }),
        json!({ "bukti_dilampirkan": true }),
    ] {
        let (kode, b) = ubah(&app, &cookie, &id, "jawab", badan).await;
        assert_eq!(kode, 409, "{b}");
        assert_eq!(b["kode"], "status_tidak_sah");
    }
    for badan in [
        json!({}),
        json!({ "tetap_ajukan": "ya" }),
        json!({ "tetap_ajukan": true, "angka_benar": true }),
    ] {
        assert_eq!(ubah(&app, &cookie, &id, "jawab", badan).await.0, 400);
    }
    // "Tidak" berarti penjual menghentikan kasusnya.
    let (kode, k) = ubah(
        &app,
        &cookie,
        &id,
        "jawab",
        json!({ "tetap_ajukan": false }),
    )
    .await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "ditutup");
    let siap = id_kasus(&app, &cookie, "SIM-1001").await;
    let (kode, _) = ubah(
        &app,
        &cookie,
        &siap,
        "jawab",
        json!({ "tetap_ajukan": true }),
    )
    .await;
    assert_eq!(kode, 409);
    assert_eq!(
        ubah(&app, &cookie, &siap, "ajukan-lagi", json!({})).await.0,
        409
    );
    let buka = json!({ "alasan": "uji" });
    assert_eq!(ubah(&app, &cookie, &siap, "buka", buka).await.0, 409);
}

#[sqlx::test]
async fn angka_benar_membuka_cek_laporan(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1003").await;
    jalankan(
        &db,
        "UPDATE pesanan SET total_cocok = false WHERE nomor = 'SIM-1003'",
    )
    .await;
    ringkasan(&app, &cookie).await;
    assert_eq!(lihat(&app, &cookie, &id).await["butuh"], "cek_laporan");
    let (kode, k) = ubah(&app, &cookie, &id, "jawab", json!({ "angka_benar": true })).await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "siap");
    assert_eq!(k["nominal"], 41_250);
}

#[sqlx::test]
async fn tutup_lalu_buka(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1001").await;
    for badan in [json!({}), json!({ "alasan": "  " })] {
        assert_eq!(ubah(&app, &cookie, &id, "tutup", badan).await.0, 400);
    }
    let (kode, k) = ubah(
        &app,
        &cookie,
        &id,
        "tutup",
        json!({ "alasan": "sudah beres" }),
    )
    .await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "ditutup");
    // Sinkron tidak menyentuh kasus yang ditutup.
    assert_eq!(
        cari(&ringkasan(&app, &cookie).await, Some("SIM-1001"))["status"],
        "ditutup"
    );
    let (kode, k) = ubah(&app, &cookie, &id, "buka", json!({ "alasan": "cek lagi" })).await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "siap");
    assert_eq!(k["nominal"], 1_953_000);
    let riwayat: Vec<_> = k["riwayat"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["ke"].as_str().unwrap(),
                p["pelaku"].as_str().unwrap(),
                p["sebab"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(riwayat[1], ("ditutup", "penjual", "sudah beres"));
    assert_eq!(riwayat[2], ("ditahan", "penjual", "cek lagi"));
    assert_eq!(riwayat[3].0, "siap");
}

#[sqlx::test]
async fn semua_rute_kasus_menolak_ruang_lain(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1007").await;
    let (_, k) = unggah_foto(&app, &cookie, &id, "foto_timbangan", PNG).await;
    let berkas = k["bukti"].as_array().unwrap();
    let berkas = berkas.iter().find(|b| b["jenis"] == "foto").unwrap()["berkas_id"]
        .as_str()
        .unwrap()
        .to_string();
    let lain = ruang_baru(&app).await;
    for (metode, rute, badan) in [
        ("GET", format!("/api/kasus/{id}"), ""),
        (
            "POST",
            format!("/api/kasus/{id}/jawab"),
            r#"{"tetap_ajukan":true}"#,
        ),
        (
            "POST",
            format!("/api/kasus/{id}/tutup"),
            r#"{"alasan":"x"}"#,
        ),
        ("POST", format!("/api/kasus/{id}/buka"), r#"{"alasan":"x"}"#),
        ("POST", format!("/api/kasus/{id}/ajukan-lagi"), ""),
        ("GET", format!("/api/berkas/{berkas}"), ""),
        ("GET", "/api/kasus/bukan-uuid".to_string(), ""),
    ] {
        let (kode, b) = kirim(&app, &lain, metode, &rute, badan).await;
        assert_eq!(kode, 404, "{metode} {rute}: {b}");
    }
    let (kode, b) = unggah_foto(&app, &lain, &id, "lainnya", PNG).await;
    assert_eq!(kode, 404, "{b}");
    assert_eq!(angka(&db, "SELECT count(*) FROM berkas").await, 1);
    assert_eq!(lihat(&app, &cookie, &id).await["status"], "siap");
    assert_eq!(ringkasan(&app, &lain).await["kasus"], json!([]));
}

#[sqlx::test]
async fn laporan_dihapus_tidak_menyisakan_tagihan(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    ringkasan(&app, &cookie).await;
    let laporan: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM laporan")
        .fetch_all(&db)
        .await
        .unwrap();
    for id in laporan {
        let rute = format!("/api/laporan/{id}");
        assert_eq!(kirim(&app, &cookie, "DELETE", &rute, "").await.0, 200);
    }
    let r = ringkasan(&app, &cookie).await;
    // Yang tersisa hanya klaim yang dasarnya pesan platform, bukan baris laporan.
    assert_eq!(r["angka"]["bisa_ditagih"], 0);
    assert_eq!(cari(&r, Some("SIM-1002"))["butuh"], "laporan_pencairan");
    for nomor in [Some("SIM-1001"), Some("SIM-1003"), Some("SIM-1007"), None] {
        assert_eq!(cari(&r, nomor)["alasan"], "tidak_ada_potongan", "{nomor:?}");
    }
}

#[sqlx::test]
async fn mode_ai_menunggu_agen(db: PgPool) {
    let app = aplikasi(Keadaan {
        otak: bersama::otak_rekaman(),
        ..keadaan(db.clone())
    });
    let cookie = ruang_baru(&app).await;
    let (kode, _) = kirim(&app, &cookie, "POST", "/api/ruang/contoh", "").await;
    assert_eq!(kode, 200);
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(r["mode_ai"], true);
    assert_eq!(r["kasus"], json!([]));
    assert_eq!(angka(&db, "SELECT count(*) FROM keputusan").await, 0);
    // Setelah ada kasus (buatan agen), sinkron jalan seperti biasa; pesan tetap milik agen.
    let ruang = ruang_tunggal(&db).await;
    let awal = sinkron(&db, &ruang).await;
    jalankan(&db, "UPDATE ruang SET hari_simulasi = '2027-01-07'").await;
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(r["kasus"].as_array().unwrap().len(), awal);
    assert_eq!(cari(&r, Some("SIM-1007"))["butuh"], "pilihan_lewat_tenggat");
    assert_eq!(angka(&db, "SELECT count(*) FROM keputusan").await, 0);
}

/// Menandai satu kasus siap sebagai terkirim; surat dan kirim baru ada di tugas 11.
async fn jadikan_terkirim(db: &PgPool, id: &str, batas: &str) {
    jalankan(
        db,
        &format!(
            "WITH s AS (
               INSERT INTO surat (ruang_id, kasus_id, versi, jenis, narasi, isi, nominal, sidik, ditulis_oleh)
               SELECT ruang_id, id, 1, 'pertama', 'uji', 'uji', nominal, sha256('uji'), 'templat'
               FROM kasus WHERE id = '{id}' RETURNING ruang_id, id, sidik),
             p AS (INSERT INTO persetujuan (ruang_id, surat_id, sidik)
               SELECT ruang_id, id, sidik FROM s RETURNING ruang_id, id, surat_id)
             INSERT INTO kiriman (ruang_id, surat_id, persetujuan_id, cara, tanggal, batas_tanggapan)
             SELECT ruang_id, surat_id, id, 'platform_tiruan', '2026-12-01', '{batas}' FROM p"
        ),
    )
    .await;
    jalankan(
        db,
        &format!("UPDATE kasus SET status = 'terkirim' WHERE id = '{id}'"),
    )
    .await;
}

async fn balas(db: &PgPool, nomor: &str, jenis: &str, tanggal: &str) {
    // Balasan platform itu dokumen yang dicatat sesudah kiriman (R45).
    jalankan(
        db,
        "UPDATE dokumen SET dibuat = clock_timestamp() WHERE tanggal = '2026-12-08'",
    )
    .await;
    jalankan(
        db,
        &format!(
            "INSERT INTO keputusan (ruang_id, dokumen_id, nomor_pesanan, jenis, tanggal, kutipan, dibaca_oleh)
             SELECT ruang_id, id, '{nomor}', '{jenis}', '{tanggal}', 'uji', 'penjual'
             FROM dokumen WHERE tanggal = '2026-12-08'
             ON CONFLICT (dokumen_id, nomor_pesanan) WHERE aktif
             DO UPDATE SET jenis = EXCLUDED.jenis, tanggal = EXCLUDED.tanggal"
        ),
    )
    .await;
}

#[sqlx::test]
async fn kasus_terkirim_hanya_mengikuti_tabel(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1001").await;
    let status = async || lihat(&app, &cookie, &id).await["status"].clone();
    jadikan_terkirim(&db, &id, "2026-12-28").await;
    // Mesin aturan tetap bilang layak, tetapi kasus terkirim tidak ditarik kembali.
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(status().await, "terkirim");
    assert_eq!(r["angka"]["sedang_ditagih"], 1_953_000);

    // Balasan sebelum tanggal kirim tidak berlaku.
    balas(&db, "SIM-1001", "keberatan_ditolak", "2026-11-30").await;
    ringkasan(&app, &cookie).await;
    assert_eq!(status().await, "terkirim");

    jalankan(&db, "UPDATE ruang SET hari_simulasi = '2026-12-29'").await;
    ringkasan(&app, &cookie).await;
    assert_eq!(status().await, "tanpa_jawaban");

    balas(&db, "SIM-1001", "keberatan_disetujui", "2026-12-29").await;
    ringkasan(&app, &cookie).await;
    assert_eq!(status().await, "dijanjikan");

    jalankan(&db, "UPDATE ruang SET hari_simulasi = '2027-03-01'").await;
    ringkasan(&app, &cookie).await;
    assert_eq!(status().await, "siap");

    // Uang masuk di laporan: kasus terkirim menjadi kembali.
    jalankan(
        &db,
        &format!("UPDATE kasus SET status = 'terkirim' WHERE id = '{id}'"),
    )
    .await;
    jalankan(
        &db,
        "INSERT INTO penyesuaian (ruang_id, laporan_id, nomor_pesanan, tanggal, tipe, jumlah, baris)
         SELECT ruang_id, id, 'SIM-1001', '2027-03-01', 'Koreksi', 1953000, 9
         FROM laporan WHERE jenis = 'penghasilan' LIMIT 1",
    )
    .await;
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(status().await, "kembali");
    assert_eq!(r["angka"]["kembali"], 1_953_000);
    let k = lihat(&app, &cookie, &id).await;
    let bukti = k["bukti"].as_array().unwrap();
    assert!(bukti.iter().any(|b| b["rupiah"] == 1_953_000), "{k}");
}

#[sqlx::test]
async fn minta_bukti_menunggu_jawaban_penjual(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1001").await;
    jadikan_terkirim(&db, &id, "2027-01-19").await;
    balas(&db, "SIM-1001", "minta_bukti", "2026-12-28").await;
    ringkasan(&app, &cookie).await;
    ringkasan(&app, &cookie).await;
    let k = lihat(&app, &cookie, &id).await;
    assert_eq!(k["status"], "ditahan");
    assert_eq!(k["butuh"], "bukti_platform");
    assert_eq!(k["pertanyaan"]["teks"], "Platform meminta bukti tambahan:");
    assert_eq!(k["pertanyaan"]["kutipan"], "uji");

    // Laporan yang menjadi bukti kasus terkirim tidak bisa dihapus (R22).
    let laporan: Uuid = sqlx::query_scalar(
        "SELECT c.laporan_id FROM bukti b JOIN komponen c ON c.id = b.komponen_id
         WHERE b.kasus_id = $1::uuid LIMIT 1",
    )
    .bind(&id)
    .fetch_one(&db)
    .await
    .unwrap();
    let rute = format!("/api/laporan/{laporan}");
    let (kode, b) = kirim(&app, &cookie, "DELETE", &rute, "").await;
    assert_eq!(kode, 409, "{b}");
    assert_eq!(b["kode"], "status_tidak_sah");

    let (kode, k) = ubah(
        &app,
        &cookie,
        &id,
        "jawab",
        json!({ "bukti_dilampirkan": true }),
    )
    .await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "siap");
}

#[sqlx::test]
async fn sinkron_2000_pesanan_cepat(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    ruang_baru(&app).await;
    let ruang = ruang_tunggal(&db).await;
    let mut isi = vec![vec![
        T("No. Pesanan"),
        T("Waktu Pesanan Dibuat"),
        T("Tanggal Dana Dilepaskan"),
        T("Total Penghasilan"),
        T("Ongkos Kirim Pengembalian Barang"),
    ]];
    for i in 0..2000 {
        let nomor: &'static str = Box::leak(format!("UJI-{i:04}").into_boxed_str());
        isi.push(vec![
            T(nomor),
            T("2026-12-02"),
            T("2026-12-10"),
            A(-100.0),
            A(-100.0),
        ]);
    }
    let berkas = db::laporan::baca(&buku(&[("Income", isi)])).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    db::laporan::simpan(&mut tx, ruang.id, "besar.xlsx", berkas)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mulai = Instant::now();
    assert_eq!(sinkron(&db, &ruang).await, 2000);
    let pertama = mulai.elapsed();
    let mulai = Instant::now();
    assert_eq!(sinkron(&db, &ruang).await, 0);
    let kedua = mulai.elapsed();
    println!("2000 pesanan: pertama {pertama:?}, kedua {kedua:?}");
    assert!(pertama.as_secs() < 10 && kedua.as_secs() < 5);
    assert_eq!(angka(&db, "SELECT count(*) FROM bukti").await, 2000);
}

#[test]
fn pesan_ragu_tidak_jadi_putusan() {
    use JenisKeputusan::TidakJelas;
    let t = "2026-12-08".parse().unwrap();
    let baca = |teks: &str| baca_aturan(teks, t, &Default::default());
    for teks in [
        "Banding SIM-1001 dapat disetujui apabila Anda mengirim bukti.",
        "Banding SIM-1001 disetujui apabila Anda mengirim bukti.",
        "Persetujuan banding SIM-1001 yang sebelumnya disetujui kini dibatalkan.",
        "Banding SIM-1001 disetujui. Setelah peninjauan ulang, keputusan tersebut kami batalkan.",
        "Banding pembeli untuk SIM-1001 disetujui.",
        "Klaim dari pembeli untuk SIM-1001 disetujui sebesar Rp200.000.",
        "Banding SIM-1001 disetujui, sedangkan SIM-1002 masih ditinjau.",
        "Setelah ditinjau ulang, kami memutuskan mendukung pembeli untuk SIM-1001.",
        "Banding SIM-1001 disetujui. Sayangnya pencairannya gagal.",
        "Setelah ditinjau ulang, kami berpihak kepada pembeli untuk SIM-1001.",
        "Setelah ditinjau, dana SIM-1001 dikembalikan ke pembeli.",
        "Banding SIM-1001 disetujui dengan syarat barang dikirim kembali.",
        "Banding SIM-1001 disetujui bilamana bukti lengkap.",
        "Apakah banding SIM-1001 disetujui?",
        "Keberatan atas banding SIM-1001 disetujui.",
    ] {
        for e in baca(teks) {
            assert_eq!(e.jenis, TidakJelas, "{teks}: {e:?}");
            assert_eq!((e.nominal, e.janji_sampai), (None, None), "{teks}");
        }
    }
    for teks in [
        "Laporan SIM-1010 sudah kami teruskan ke tim terkait dan akan diprioritaskan.",
        "Banding SIM-1001 sedang ditinjau.",
    ] {
        assert_eq!(
            baca(teks)[0].jenis,
            JenisKeputusan::BukanKeputusan,
            "{teks}"
        );
    }
    // Nomor dicocokkan utuh: SIM-1001 tidak ikut kalimat SIM-10010.
    let e = baca("Banding SIM-10010 ditolak. Banding SIM-1001 disetujui.");
    let jenis: Vec<_> = e.iter().map(|e| e.jenis).collect();
    assert_eq!(
        jenis,
        [
            JenisKeputusan::BandingDitolak,
            JenisKeputusan::BandingDisetujui
        ]
    );
    // Nominal hanya dari kalimat putusan.
    let e = baca("Klaim SIM-1002 disetujui. Harga barang Rp5.000.000.");
    assert_eq!(e[0].jenis, JenisKeputusan::KlaimDisetujui);
    assert_eq!(e[0].nominal, None);
}

#[test]
fn nomor_angka_dikenali_dari_daftar() {
    let t = "2026-12-08".parse().unwrap();
    let dikenal = ["2612081234".to_string()].into();
    let e = baca_aturan("Banding 2612081234 disetujui. Resi 99887766.", t, &dikenal);
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].nomor_pesanan.as_deref(), Some("2612081234"));
}

#[sqlx::test]
async fn pesan_tanpa_nomor_disimpan_dan_ditandai(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    jalankan(
        &db,
        "UPDATE dokumen SET teks = 'Banding Anda disetujui.', dibaca_pada = NULL
         WHERE tanggal = '2026-12-12'",
    )
    .await;
    jalankan(&db, "DELETE FROM keputusan WHERE tanggal = '2026-12-12'").await;
    ringkasan(&app, &cookie).await;
    let sql = "SELECT count(*) FROM keputusan
               WHERE nomor_pesanan = '?' AND jenis = 'tidak_jelas'";
    assert_eq!(angka(&db, sql).await, 1);
    let (kode, data) = kirim(&app, &cookie, "GET", "/api/data", "").await;
    assert_eq!(kode, 200, "{data}");
    let tanda: Vec<bool> = data["pesan"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["tanpa_nomor"].as_bool().unwrap())
        .collect();
    assert_eq!(tanda.iter().filter(|&&t| t).count(), 1, "{data}");
}

#[sqlx::test]
async fn balasan_belum_jelas_tidak_menghanguskan(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1001").await;
    jadikan_terkirim(&db, &id, "2026-12-20").await;
    balas(&db, "SIM-1001", "tidak_jelas", "2026-12-05").await;
    assert_eq!(lihat(&app, &cookie, &id).await["status"], "terkirim");
    ringkasan(&app, &cookie).await;
    assert_eq!(lihat(&app, &cookie, &id).await["status"], "terkirim");
}

#[sqlx::test]
async fn unggah_dan_hapus_menyinkronkan(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let status = "SELECT count(*) FROM kasus k JOIN pesanan p ON p.id = k.pesanan_id
                  WHERE p.nomor = 'SIM-1001' AND k.status = 'siap'";
    assert_eq!(angka(&db, status).await, 1);
    let laporan: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM laporan")
        .fetch_all(&db)
        .await
        .unwrap();
    for id in laporan {
        let rute = format!("/api/laporan/{id}");
        assert_eq!(kirim(&app, &cookie, "DELETE", &rute, "").await.0, 200);
    }
    // Tanpa GET /ruang di antaranya.
    assert_eq!(angka(&db, status).await, 0);
    // R56: periodenya harus mencakup persetujuan 15 Des.
    let berkas = buku(&[
        (
            "Summary",
            vec![
                vec![T("Dari"), T("2026-12-01")],
                vec![T("ke"), T("2026-12-27")],
            ],
        ),
        (
            "Income",
            vec![
                vec![
                    T("No. Pesanan"),
                    T("Total Penghasilan"),
                    T("Ongkos Kirim Pengembalian Barang"),
                    T("Tanggal Dana Dilepaskan"),
                ],
                vec![T("SIM-1001"), A(-5000.0), A(-5000.0), T("2026-12-10")],
            ],
        ),
    ]);
    assert_eq!(unggah_laporan(&app, &cookie, &berkas).await.0, 200);
    assert_eq!(angka(&db, status).await, 1);
}

#[sqlx::test]
async fn laporan_pencairan_ditanyakan(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1002").await;
    jalankan(&db, "DELETE FROM laporan WHERE jenis = 'penghasilan'").await;
    ringkasan(&app, &cookie).await;
    let k = lihat(&app, &cookie, &id).await;
    assert_eq!(k["butuh"], "laporan_pencairan");
    assert_eq!(
        k["pertanyaan"]["teks"],
        "Laporanmu belum mencakup 8 Des 2026 sampai 17 Des 2026. Unggah laporan periode itu, \
         atau cek Seller Centre: apakah uangnya memang belum masuk?"
    );
    for badan in [
        json!({ "angka_benar": true }),
        json!({ "belum_masuk": false }),
    ] {
        let kode = ubah(&app, &cookie, &id, "jawab", badan).await.0;
        assert!(kode == 400 || kode == 409, "{kode}");
    }
    let (kode, k) = ubah(&app, &cookie, &id, "jawab", json!({ "belum_masuk": true })).await;
    assert_eq!(kode, 200, "{k}");
    assert_eq!(k["status"], "siap");
    // Janji SIM-1015 lewat, tetapi laporan belum sampai ke sana.
    jalankan(&db, "UPDATE ruang SET hari_simulasi = '2027-01-07'").await;
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(cari(&r, Some("SIM-1015"))["status"], "ditahan");
    assert_eq!(cari(&r, Some("SIM-1015"))["butuh"], "laporan_pencairan");
}

#[sqlx::test]
async fn pindah_tanpa_medan_wajib_ditolak(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let ruang = ruang_tunggal(&db).await;
    for (nomor, ke) in [
        ("SIM-1001", Status::Ditahan),
        ("SIM-1001", Status::TidakDitagih),
        ("SIM-1001", Status::Menunggu),
    ] {
        let id = id_kasus(&app, &cookie, nomor).await.parse().unwrap();
        let mut tx = db.begin().await.unwrap();
        let hasil = kasus::pindah(&mut tx, &ruang, id, ke, Pelaku::Sistem, "uji").await;
        assert!(
            matches!(hasil, Err(Galat::StatusTidakSah)),
            "{ke:?} {hasil:?}"
        );
    }
}

#[sqlx::test]
async fn berkas_tidak_disimpan_peramban(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1007").await;
    assert_eq!(unggah_foto(&app, &cookie, &id, "lainnya", PNG).await.0, 200);
    let berkas: Uuid = sqlx::query_scalar("SELECT id FROM berkas")
        .fetch_one(&db)
        .await
        .unwrap();
    let rute = format!("/api/berkas/{berkas}");
    let header = [HOST, ASAL, ("cookie", cookie.as_str())];
    let (_, header, _) = minta_lengkap(app.clone(), "GET", &rute, &header, "").await;
    assert_eq!(header["cache-control"], "private, no-store");
}

#[sqlx::test]
async fn pernah_dikirim_tetap_melindungi_laporan(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1001").await;
    jadikan_terkirim(&db, &id, "2027-01-20").await;
    jalankan(
        &db,
        &format!("UPDATE kasus SET status = 'ditutup' WHERE id = '{id}'"),
    )
    .await;
    let laporan: Vec<Uuid> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT DISTINCT c.laporan_id FROM bukti b JOIN komponen c ON c.id = b.komponen_id
         WHERE b.kasus_id = '{id}'"
    )))
    .fetch_all(&db)
    .await
    .unwrap();
    let rute = format!("/api/laporan/{}", laporan[0]);
    assert_eq!(kirim(&app, &cookie, "DELETE", &rute, "").await.0, 409);
}

#[sqlx::test]
async fn total_toko_hanya_melihat_pph_di_jendela(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    // Pesanan dengan PPh 22 di luar 1-5 Agustus tidak boleh menahan kasus toko.
    jalankan(
        &db,
        "INSERT INTO komponen (ruang_id, pesanan_id, laporan_id, sheet, baris, nama, jumlah,
           dilepas_pada, no_pengajuan)
         SELECT c.ruang_id, p.id, c.laporan_id, c.sheet, 999, 'PPh 22', -100, '2026-09-10', 'uji'
         FROM komponen c JOIN pesanan p ON p.nomor = 'SIM-1001' LIMIT 1",
    )
    .await;
    jalankan(
        &db,
        "UPDATE pesanan SET total_cocok = false WHERE nomor = 'SIM-1001'",
    )
    .await;
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(cari(&r, None)["status"], "siap", "{r}");
}

#[sqlx::test]
async fn tanggal_pesanan_tak_diketahui_minta_ekspor(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1007").await;
    jalankan(
        &db,
        "UPDATE pesanan SET dibuat_pada = NULL WHERE nomor = 'SIM-1007'",
    )
    .await;
    ringkasan(&app, &cookie).await;
    let k = lihat(&app, &cookie, &id).await;
    assert_eq!(k["butuh"], "cek_laporan");
    assert_eq!(
        k["pertanyaan"]["teks"],
        "Unggah ekspor pesanan supaya tanggalnya diketahui."
    );
}

#[sqlx::test]
async fn kunci_membaca_hari_terbaru(db: PgPool) {
    let _ = contoh(&db).await;
    let ruang = ruang_tunggal(&db).await;
    jalankan(&db, "UPDATE ruang SET hari_simulasi = '2027-01-07'").await;
    let mut tx = db.begin().await.unwrap();
    let (mode, hari) = db::laporan::kunci(&mut tx, ruang.id).await.unwrap();
    assert_eq!(
        (mode.as_str(), hari.to_string().as_str()),
        ("contoh", "2027-01-07")
    );
}

#[sqlx::test]
async fn pph_positif_pada_pesanan_tak_cocok_menahan_toko(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    jalankan(
        &db,
        "INSERT INTO komponen (ruang_id, pesanan_id, laporan_id, sheet, baris, nama, jumlah,
           dilepas_pada, no_pengajuan)
         SELECT c.ruang_id, p.id, c.laporan_id, c.sheet, 999, 'PPh 22', 100, '2026-09-10', 'uji'
         FROM komponen c JOIN pesanan p ON p.nomor = 'SIM-1001' LIMIT 1",
    )
    .await;
    jalankan(
        &db,
        "UPDATE pesanan SET total_cocok = false WHERE nomor = 'SIM-1001'",
    )
    .await;
    let r = ringkasan(&app, &cookie).await;
    assert_eq!(cari(&r, None)["butuh"], "cek_laporan", "{r}");
}

#[sqlx::test]
async fn pencairan_tanpa_persetujuan_tidak_500(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let id = id_kasus(&app, &cookie, "SIM-1002").await;
    jalankan(
        &db,
        "UPDATE kasus SET status = 'ditahan', butuh = 'laporan_pencairan'
         WHERE pesanan_id = (SELECT id FROM pesanan WHERE nomor = 'SIM-1002')",
    )
    .await;
    jalankan(&db, "UPDATE keputusan SET aktif = false").await;
    let k = lihat(&app, &cookie, &id).await;
    assert_eq!(
        k["pertanyaan"]["teks"],
        "Laporanmu belum mencakup masa pencairan klaim ini. Unggah laporan periode itu, \
         atau cek Seller Centre: apakah uangnya memang belum masuk?"
    );
}

#[sqlx::test]
async fn mode_balasan_dibaca_di_bawah_kunci(db: PgPool) {
    let (app, cookie) = contoh(&db).await;
    let mut tx = db.begin().await.unwrap();
    sqlx::query("UPDATE ruang SET mode = 'sendiri'")
        .execute(&mut *tx)
        .await
        .unwrap();
    let tugas = tokio::spawn(async move { ringkasan(&app, &cookie).await });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    tx.commit().await.unwrap();
    assert_eq!(tugas.await.unwrap()["mode"], "sendiri");
}

#[sqlx::test]
async fn pesan_nomor_angka_dibaca_ulang_saat_laporan_masuk(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    jalankan(
        &db,
        "INSERT INTO dokumen (ruang_id, asal, tanggal, teks)
         SELECT id, 'tempel', '2026-12-08', 'Banding 2612081234 disetujui.' FROM ruang",
    )
    .await;
    ringkasan(&app, &cookie).await;
    let tanya = "SELECT count(*) FROM keputusan WHERE nomor_pesanan = '?' AND aktif";
    assert_eq!(angka(&db, tanya).await, 1);
    let berkas = buku(&[(
        "Income",
        vec![
            vec![
                T("No. Pesanan"),
                T("Total Penghasilan"),
                T("Ongkos Kirim Pengembalian Barang"),
                T("Tanggal Dana Dilepaskan"),
            ],
            vec![T("2612081234"), A(-5000.0), A(-5000.0), T("2026-12-10")],
        ],
    )]);
    let (kode, badan) = unggah_laporan(&app, &cookie, &berkas).await;
    assert_eq!(kode, 200, "{badan}");
    assert_eq!(angka(&db, tanya).await, 0);
    let sql = "SELECT count(*) FROM keputusan
               WHERE nomor_pesanan = '2612081234' AND jenis = 'banding_disetujui' AND aktif";
    assert_eq!(angka(&db, sql).await, 1);
}
