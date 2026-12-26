mod bersama;
#[path = "bersama/xlsx.rs"]
#[allow(dead_code)]
mod xlsx;

use axum::{body::Body, http::Request};
use bersama::{keadaan, minta_lengkap};
use futures_util::StreamExt;
use penagih_hak::{
    Keadaan,
    agen::{Keluaran, Otak, Rekaman, baca::baca_semua, putaran},
    aplikasi, db,
    galat::Galat,
    kasus,
    rute::ruang::{Mode, Ruang},
    simulasi,
    surat::{self, Penulis},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;
use xlsx::{A, K, T, buku};

const NARASI: &str = "Mohon dana ini dikembalikan. Terima kasih.";

struct Toko {
    k: Keadaan,
    id: Uuid,
    cookie: String,
}

/// Toko contoh dengan pesan terbaca dan kasusnya sudah ada, tanpa AI.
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
    let ruang = ruang(db, id).await;
    baca_semua(db, &ruang, &Otak::Mati, None).await.unwrap();
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &ruang).await.unwrap();
    tx.commit().await.unwrap();
    Toko {
        k: keadaan(db.clone()),
        id,
        cookie: format!("ruang={token}"),
    }
}

async fn ruang(db: &PgPool, id: Uuid) -> Ruang {
    let hari_ini = sqlx::query_scalar("SELECT hari_simulasi FROM ruang WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await
        .unwrap();
    Ruang {
        id,
        mode: Mode::Contoh,
        hari_ini,
    }
}

async fn minta(t: &Toko, metode: &str, rute: &str, badan: Value) -> (u16, Value) {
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

/// Permintaan yang harus berhasil.
async fn ok(t: &Toko, metode: &str, rute: &str, badan: Value) -> Value {
    let (kode, balasan) = minta(t, metode, rute, badan).await;
    assert_eq!(kode, 200, "{metode} {rute}: {balasan}");
    balasan
}

async fn id_kasus(db: &PgPool, t: &Toko, nomor: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT k.id FROM kasus k JOIN pesanan p ON p.id = k.pesanan_id
         WHERE k.ruang_id = $1 AND p.nomor = $2",
    )
    .bind(t.id)
    .bind(nomor)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn lihat(t: &Toko, kasus: Uuid) -> Value {
    ok(t, "GET", &format!("/api/kasus/{kasus}"), Value::Null).await
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

async fn susun(db: &PgPool, t: &Toko, kasus: Uuid) -> surat::Surat {
    let ruang = ruang(db, t.id).await;
    let mut tx = db.begin().await.unwrap();
    let s = surat::susun(&mut tx, &ruang, kasus, NARASI, Penulis::Ai)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    s
}

/// Setujui lewat rute, lalu jalankan jalan kirimnya.
async fn setujui_kirim(db: &PgPool, t: &Toko, kasus: Uuid, s: &surat::Surat) {
    let badan = json!({ "surat_id": s.id.to_string(), "sidik": hex(&s.sidik) });
    let j = ok(t, "POST", &format!("/api/kasus/{kasus}/setujui"), badan).await;
    let jalan = j["jalan_id"].as_str().unwrap().parse().unwrap();
    let ruang = ruang(db, t.id).await;
    let aliran = putaran::lanjut(&t.k, &ruang, jalan).await.unwrap();
    aliran.collect::<Vec<_>>().await;
    assert_eq!(lihat(t, kasus).await["status"], "terkirim");
}

async fn terkirim(db: &PgPool, t: &Toko, nomor: &str) -> Uuid {
    let id = id_kasus(db, t, nomor).await;
    let s = susun(db, t, id).await;
    setujui_kirim(db, t, id, &s).await;
    id
}

async fn maju(t: &Toko, hari_kerja: u32) -> Value {
    let badan = json!({ "hari_kerja": hari_kerja });
    ok(t, "POST", "/api/simulasi/maju", badan).await
}

async fn balas(t: &Toko, kasus: Uuid, jenis: &str) {
    let badan = json!({ "kasus_id": kasus.to_string(), "jenis": jenis });
    ok(t, "POST", "/api/simulasi/balas", badan).await;
}

async fn cairkan(t: &Toko, kasus: Uuid) {
    let badan = json!({ "kasus_id": kasus.to_string() });
    ok(t, "POST", "/api/simulasi/cairkan", badan).await;
}

/// Tanpa AI arti balasan ditanyakan ke penjual; ini jawabannya.
async fn tafsirkan(t: &Toko, kasus: Uuid, jenis: &str) {
    let d = lihat(t, kasus).await;
    assert_eq!(d["pertanyaan"]["cara"], "pilih_arti_balasan", "{d}");
    let id = d["pertanyaan"]["keputusan_id"].as_str().unwrap();
    let rute = format!("/api/keputusan/{id}/koreksi");
    ok(t, "POST", &rute, json!({ "jenis": jenis })).await;
}

async fn berkas(t: &Toko, kasus: Uuid) -> (u16, axum::http::HeaderMap, String) {
    let permintaan = Request::get(format!("/api/kasus/{kasus}/berkas-sengketa"))
        .header("cookie", &t.cookie)
        .body(Body::empty())
        .unwrap();
    let balasan = aplikasi(t.k.clone()).oneshot(permintaan).await.unwrap();
    let (kode, header) = (balasan.status().as_u16(), balasan.headers().clone());
    let isi = axum::body::to_bytes(balasan.into_body(), usize::MAX)
        .await
        .unwrap();
    (kode, header, String::from_utf8(isi.into()).unwrap())
}

#[sqlx::test]
async fn diam_14_hari_kerja(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    let menunggu = id_kasus(&db, &t, "SIM-1015").await;

    assert_eq!(maju(&t, 14).await["hari_ini"], "2027-01-19");
    assert_eq!(lihat(&t, id).await["status"], "terkirim");
    // R31: janji SIM-1015 lewat 6 Jan dan belum ada laporan yang mencakupnya.
    assert_eq!(lihat(&t, menunggu).await["status"], "ditahan");

    maju(&t, 1).await;
    assert_eq!(lihat(&t, id).await["status"], "tanpa_jawaban");

    for badan in [
        json!({ "hari_kerja": 0 }),
        json!({ "hari_kerja": 21 }),
        json!({ "hari_kerja": "1" }),
        json!({}),
    ] {
        let (kode, b) = minta(&t, "POST", "/api/simulasi/maju", badan).await;
        assert_eq!((kode, &b["kode"]), (400, &json!("masukan_salah")));
    }
}

#[sqlx::test]
async fn surat_lanjutan_butuh_izin_baru(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    let pertama = susun(&db, &t, id).await;
    setujui_kirim(&db, &t, id, &pertama).await;
    maju(&t, 15).await;

    let badan = json!({ "narasi": NARASI });
    let d = ok(&t, "POST", &format!("/api/kasus/{id}/surat"), badan).await;
    assert_eq!(d["status"], "siap");
    assert_eq!(
        (&d["surat"]["versi"], &d["surat"]["jenis"]),
        (&json!(2), &json!("lanjutan"))
    );
    assert!(
        d["surat"]["isi"]
            .as_str()
            .unwrap()
            .contains("Surat lanjutan")
    );

    let r = ruang(&db, t.id).await;
    let mut tx = db.begin().await.unwrap();
    let hasil = surat::kirim(&mut tx, &r, id, "platform_tiruan", r.hari_ini).await;
    assert!(matches!(hasil, Err(Galat::StatusTidakSah)));
    drop(tx);

    let lama = json!({ "surat_id": pertama.id.to_string(), "sidik": hex(&pertama.sidik) });
    let (kode, b) = minta(&t, "POST", &format!("/api/kasus/{id}/setujui"), lama).await;
    assert_eq!((kode, &b["kode"]), (409, &json!("surat_berubah")));

    let kedua = susun(&db, &t, id).await;
    setujui_kirim(&db, &t, id, &kedua).await;
}

#[sqlx::test]
async fn balasan_setuju_lalu_cair(db: PgPool) {
    let mut t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    // Balasan tiruan tidak mengubah status sendiri; Pembaca yang menentukan artinya.
    let entri = json!({ "entri": [{ "nomor_pesanan": "SIM-1001", "jenis": "keberatan_disetujui",
        "nominal": null, "janji_hari_kerja": null,
        "kutipan": "Keberatan Anda untuk SIM-1001 disetujui." }] });
    t.k.otak = Arc::new(Otak::Rekaman(Rekaman::new([Keluaran {
        teks: Some(entri.to_string()),
        ..Default::default()
    }])));
    balas(&t, id, "setuju").await;
    let d = lihat(&t, id).await;
    assert_eq!(
        (&d["status"], &d["janji_sampai"]),
        (&json!("dijanjikan"), &json!("2027-01-19"))
    );
    let asal: String =
        sqlx::query_scalar("SELECT asal FROM dokumen WHERE ruang_id = $1 ORDER BY dibuat DESC")
            .bind(t.id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(asal, "platform_tiruan");

    cairkan(&t, id).await;
    let d = lihat(&t, id).await;
    assert_eq!(d["status"], "kembali");
    let sebab = d["riwayat"].as_array().unwrap().last().unwrap()["sebab"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        sebab.contains("pencairan-simulasi-SIM-1001.xlsx, sheet Adjustment baris 2"),
        "{sebab}"
    );
    let ditunjuk: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM bukti WHERE kasus_id = $1 AND penyesuaian_id IS NOT NULL",
    )
    .bind(id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(ditunjuk, 1);
    let badan = json!({ "kasus_id": id.to_string() });
    let (kode, _) = minta(&t, "POST", "/api/simulasi/cairkan", badan).await;
    assert_eq!(kode, 409);

    // PPh 22 tidak bernomor pesanan.
    let pph: Uuid =
        sqlx::query_scalar("SELECT id FROM kasus WHERE ruang_id = $1 AND pesanan_id IS NULL")
            .bind(t.id)
            .fetch_one(&db)
            .await
            .unwrap();
    let s = susun(&db, &t, pph).await;
    setujui_kirim(&db, &t, pph, &s).await;
    cairkan(&t, pph).await;
    assert_eq!(lihat(&t, pph).await["status"], "kembali");
}

#[sqlx::test]
async fn janji_lewat_ditagih_lagi(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    balas(&t, id, "setuju").await;
    tafsirkan(&t, id, "keberatan_disetujui").await;
    maju(&t, 14).await;
    assert_eq!(lihat(&t, id).await["status"], "dijanjikan");
    maju(&t, 1).await;
    let d = lihat(&t, id).await;
    assert_eq!(
        (&d["status"], &d["nominal"]),
        (&json!("siap"), &json!(1_953_000))
    );
    let s = susun(&db, &t, id).await;
    assert_eq!((s.versi, s.jenis.as_str()), (2, "lanjutan"));
}

#[sqlx::test]
async fn balasan_tolak_lalu_ajukan_lagi(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    balas(&t, id, "tolak").await;
    // Belum jelas artinya, jadi tidak diputuskan sendiri dan tidak dianggap diam.
    assert_eq!(lihat(&t, id).await["status"], "terkirim");
    maju(&t, 15).await;
    assert_eq!(lihat(&t, id).await["status"], "terkirim");
    tafsirkan(&t, id, "keberatan_ditolak").await;
    assert_eq!(lihat(&t, id).await["status"], "ditolak_platform");
    assert_eq!(berkas(&t, id).await.0, 200);

    let d = ok(
        &t,
        "POST",
        &format!("/api/kasus/{id}/ajukan-lagi"),
        Value::Null,
    )
    .await;
    assert_eq!(d["status"], "siap");
    let s = susun(&db, &t, id).await;
    assert_eq!((s.versi, s.jenis.as_str()), (2, "lanjutan"));
    setujui_kirim(&db, &t, id, &s).await;
    // Penolakan lama tidak menjawab surat baru (R45).
    assert_eq!(lihat(&t, id).await["pertanyaan"], Value::Null);
}

#[sqlx::test]
async fn balasan_minta_bukti(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    balas(&t, id, "minta_bukti").await;
    tafsirkan(&t, id, "minta_bukti").await;
    let cek = |d: &Value| {
        assert_eq!(
            (&d["status"], &d["butuh"]),
            (&json!("ditahan"), &json!("bukti_platform"))
        );
    };
    cek(&lihat(&t, id).await);
    maju(&t, 20).await;
    let d = lihat(&t, id).await;
    cek(&d);
    assert!(
        d["pertanyaan"]["kutipan"]
            .as_str()
            .unwrap()
            .contains("foto")
    );

    let batas = "XX";
    let badan = format!(
        "--{batas}\r\ncontent-disposition: form-data; name=\"jenis\"\r\n\r\nlainnya\r\n\
         --{batas}\r\ncontent-disposition: form-data; name=\"berkas\"; filename=\"a.webp\"\r\n\r\n\
         RIFF0000WEBPVP8 \r\n--{batas}--\r\n"
    );
    let tipe = format!("multipart/form-data; boundary={batas}");
    let header = [
        ("host", "penagih.test"),
        ("origin", "https://penagih.test"),
        ("cookie", t.cookie.as_str()),
        ("content-type", tipe.as_str()),
    ];
    let rute = format!("/api/kasus/{id}/foto");
    let (kode, _, b) = minta_lengkap(aplikasi(t.k.clone()), "POST", &rute, &header, &badan).await;
    assert_eq!(kode, 200, "{b}");

    let rute = format!("/api/kasus/{id}/jawab");
    let d = ok(&t, "POST", &rute, json!({ "bukti_dilampirkan": true })).await;
    assert_eq!(
        (&d["status"], &d["surat"]["versi"]),
        (&json!("siap"), &json!(2)),
        "{d}"
    );
    assert!(
        d["surat"]["isi"]
            .as_str()
            .unwrap()
            .contains("Foto pendukung")
    );
}

#[sqlx::test]
async fn uang_cair_sebagian(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    unggah(&db, &t, &[("Pengembalian ongkir retur", 953_000.0)]).await;
    assert_eq!(lihat(&t, id).await["status"], "terkirim");

    maju(&t, 15).await;
    let s = susun(&db, &t, id).await;
    assert_eq!(s.nominal.0, 1_000_000);
    assert!(
        s.isi.contains("sisa Rp1.000.000 belum dikembalikan"),
        "{}",
        s.isi
    );
    let (kode, _, isi) = berkas(&t, id).await;
    assert_eq!(kode, 200);
    for bagian in [
        "28 Des 2026 - Uang masuk Rp953.000 (susulan.xlsx, sheet Adjustment, baris 2)",
        "Sisa tagihan saat ini: Rp1.000.000",
    ] {
        assert!(isi.contains(bagian), "{bagian}\n{isi}");
    }
}

/// Laporan berisi penyesuaian untuk SIM-1001, masuk seperti unggahan biasa.
async fn unggah(db: &PgPool, t: &Toko, baris: &[(&'static str, f64)]) {
    let judul = [
        "No.",
        "Tanggal Penyesuaian",
        "Tipe Penyesuaian",
        "Alasan",
        "Biaya Penyesuaian",
        "No. Pesanan",
    ];
    let mut sesuai: Vec<Vec<_>> = vec![judul.map(T).into()];
    for &(tipe, jumlah) in baris {
        let (tanggal, nomor) = (T("2026-12-28"), T("SIM-1001"));
        sesuai.push(vec![A(1.0), tanggal, T(tipe), K, A(jumlah), nomor]);
    }
    let isi = buku(&[
        (
            "Income",
            vec![vec![T("No. Pesanan"), T("Total Penghasilan")]],
        ),
        ("Adjustment", sesuai),
    ]);
    let berkas = db::laporan::baca(&isi).await.unwrap();
    let r = ruang(db, t.id).await;
    let mut tx = db.begin().await.unwrap();
    db::laporan::simpan(&mut tx, t.id, "susulan.xlsx", berkas)
        .await
        .unwrap();
    kasus::sinkron(&mut tx, &r).await.unwrap();
    tx.commit().await.unwrap();
}

#[sqlx::test]
async fn berkas_sengketa_lengkap(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    assert_eq!(berkas(&t, id).await.0, 404);
    let s = susun(&db, &t, id).await;
    setujui_kirim(&db, &t, id, &s).await;
    assert_eq!(berkas(&t, id).await.0, 404);
    maju(&t, 15).await;

    let (kode, header, isi) = berkas(&t, id).await;
    assert_eq!(kode, 200);
    assert_eq!(header["content-type"], "text/plain; charset=utf-8");
    assert_eq!(
        header["content-disposition"],
        "attachment; filename=\"berkas-sengketa-SIM-1001.txt\""
    );
    assert_eq!(header["cache-control"], "no-store");
    let letak = |bagian: &str| {
        isi.find(bagian)
            .unwrap_or_else(|| panic!("{bagian}\n{isi}"))
    };
    let urutan = [
        "Urutan kejadian",
        "15 Des 2026 - Pesan platform: \"Banding Anda untuk SIM-1001 disetujui",
        "28 Des 2026 - Surat pertama dikirim",
        "19 Jan 2027 - Batas tanggapan lewat tanpa jawaban",
        "Surat yang dikirim",
        "Kepada: Platform tiruan",
        "\nDaftar bukti\n",
        "Ringkasan isi pasal Permendag 19/2026",
        "Pasal 10",
    ]
    .map(letak);
    assert!(urutan.is_sorted(), "{isi}");
    for bagian in [
        NARASI,
        "Pasal 11",
        "Pasal 14",
        "https://pasal.id/",
        "Ongkos Kirim Pengembalian Barang",
    ] {
        letak(bagian);
    }
    assert!(!isi.contains("pembeli_rekaan") && !isi.contains("0800-0000"));

    let lain = toko(&db).await;
    assert_eq!(berkas(&lain, id).await.0, 404);
}

#[sqlx::test]
async fn simulasi_ditolak_di_ruang_sendiri(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    let lain = toko(&db).await;
    for (rute, badan) in [
        (
            "balas",
            json!({ "kasus_id": id.to_string(), "jenis": "setuju" }),
        ),
        ("cairkan", json!({ "kasus_id": id.to_string() })),
    ] {
        let (kode, b) = minta(&lain, "POST", &format!("/api/simulasi/{rute}"), badan).await;
        assert_eq!((kode, &b["kode"]), (404, &json!("tidak_ada")), "{rute}");
    }

    sqlx::query("UPDATE ruang SET mode = 'sendiri' WHERE id = $1")
        .bind(t.id)
        .execute(&db)
        .await
        .unwrap();
    for (rute, badan) in [
        ("maju", json!({ "hari_kerja": 1 })),
        (
            "balas",
            json!({ "kasus_id": id.to_string(), "jenis": "setuju" }),
        ),
        ("cairkan", json!({ "kasus_id": id.to_string() })),
    ] {
        let (kode, b) = minta(&t, "POST", &format!("/api/simulasi/{rute}"), badan).await;
        assert_eq!(
            (kode, &b["kode"]),
            (409, &json!("status_tidak_sah")),
            "{rute}"
        );
    }
    let jumlah: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM dokumen WHERE ruang_id = $1),
                (SELECT count(*) FROM laporan WHERE ruang_id = $1)",
    )
    .bind(t.id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(jumlah, (8, 3));
    assert_eq!(ruang(&db, t.id).await.hari_ini, simulasi::HARI_INI);
}

#[sqlx::test]
async fn dua_kasus_terkirim_penjual_memilih(db: PgPool) {
    let t = toko(&db).await;
    let satu = terkirim(&db, &t, "SIM-1001").await;
    let dua = terkirim(&db, &t, "SIM-1003").await;
    // Data contoh tidak punya pesanan dengan dua potongan, jadi dipindahkan.
    sqlx::query(
        "UPDATE kasus SET pesanan_id = (SELECT pesanan_id FROM kasus WHERE id = $1) WHERE id = $2",
    )
    .bind(satu)
    .bind(dua)
    .execute(&db)
    .await
    .unwrap();

    balas(&t, satu, "setuju").await;
    tafsirkan(&t, satu, "keberatan_disetujui").await;
    for id in [satu, dua] {
        let d = lihat(&t, id).await;
        assert_eq!(d["status"], "terkirim");
        assert_eq!(d["pertanyaan"]["cara"], "pilih_kasus", "{d}");
    }
    let rute = format!("/api/kasus/{satu}/jawab");
    let d = ok(&t, "POST", &rute, pilihan(&t, satu, true).await).await;
    assert_eq!(d["status"], "dijanjikan");
    maju(&t, 1).await;
    let d = lihat(&t, dua).await;
    assert_eq!(
        (&d["status"], &d["pertanyaan"]),
        (&json!("terkirim"), &Value::Null)
    );
}

/// Dua balasan ambigu, satu diartikan setuju, satunya dibiarkan.
async fn dijanjikan_dengan_sisa_ambigu(db: &PgPool, t: &Toko) -> Uuid {
    let id = terkirim(db, t, "SIM-1001").await;
    balas(t, id, "tolak").await;
    balas(t, id, "setuju").await;
    tafsirkan(t, id, "keberatan_disetujui").await;
    assert_eq!(lihat(t, id).await["status"], "dijanjikan");
    id
}

#[sqlx::test]
async fn balasan_ambigu_tersisa_tidak_menghalangi_uang(db: PgPool) {
    let t = toko(&db).await;
    let id = dijanjikan_dengan_sisa_ambigu(&db, &t).await;
    cairkan(&t, id).await;
    assert_eq!(lihat(&t, id).await["status"], "kembali");
}

#[sqlx::test]
async fn balasan_ambigu_tersisa_tidak_menghalangi_surat_lanjutan(db: PgPool) {
    let t = toko(&db).await;
    let id = dijanjikan_dengan_sisa_ambigu(&db, &t).await;
    maju(&t, 15).await;
    assert_eq!(lihat(&t, id).await["status"], "siap");
    assert_eq!(susun(&db, &t, id).await.versi, 2);
}

#[sqlx::test]
async fn pesan_susulan_ambigu_di_ruang_sendiri(db: PgPool) {
    let t = toko(&db).await;
    let id = id_kasus(&db, &t, "SIM-1001").await;
    sqlx::query("UPDATE ruang SET mode = 'sendiri' WHERE id = $1")
        .bind(t.id)
        .execute(&db)
        .await
        .unwrap();
    let r = Ruang {
        mode: Mode::Sendiri,
        ..ruang(&db, t.id).await
    };
    let mut tx = db.begin().await.unwrap();
    let s = surat::susun(&mut tx, &r, id, NARASI, Penulis::Ai)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let badan = json!({ "surat_id": s.id.to_string(), "sidik": hex(&s.sidik),
        "tanggal": "2026-12-28" });
    ok(&t, "POST", &format!("/api/kasus/{id}/kirim-sendiri"), badan).await;
    let tempel = |teks: &str| json!({ "teks": teks, "tanggal": "2026-12-28" });
    let setuju = tempel("Keberatan Anda untuk SIM-1001 disetujui.");
    ok(&t, "POST", "/api/pesan", setuju).await;
    tafsirkan(&t, id, "keberatan_disetujui").await;
    let susulan = tempel("Keberatan Anda untuk SIM-1001 sudah kami terima.");
    ok(&t, "POST", "/api/pesan", susulan).await;
    unggah(&db, &t, &[("Pengembalian ongkir retur", 1_953_000.0)]).await;
    assert_eq!(lihat(&t, id).await["status"], "kembali");
}

/// SIM-1001 dan SIM-1003 terkirim, lalu dijadikan dua kasus satu pesanan.
async fn dua_terkirim(db: &PgPool, t: &Toko) -> (Uuid, Uuid) {
    let satu = terkirim(db, t, "SIM-1001").await;
    let dua = terkirim(db, t, "SIM-1003").await;
    // Data contoh tidak punya pesanan dengan dua potongan, jadi dipindahkan.
    sqlx::query(
        "UPDATE kasus SET pesanan_id = (SELECT pesanan_id FROM kasus WHERE id = $1) WHERE id = $2",
    )
    .bind(satu)
    .bind(dua)
    .execute(db)
    .await
    .unwrap();
    (satu, dua)
}

#[sqlx::test]
async fn balasan_belum_dipilih_tetap_ditanyakan(db: PgPool) {
    let t = toko(&db).await;
    let (satu, dua) = dua_terkirim(&db, &t).await;
    balas(&t, satu, "setuju").await;
    tafsirkan(&t, satu, "keberatan_disetujui").await;
    cairkan(&t, satu).await;
    assert_eq!(lihat(&t, satu).await["status"], "kembali");
    // Sinkron lagi tanpa data baru.
    ok(&t, "GET", "/api/ruang", Value::Null).await;
    let d = lihat(&t, dua).await;
    assert_eq!(
        (&d["status"], &d["pertanyaan"]["cara"]),
        (&json!("terkirim"), &json!("pilih_kasus")),
        "{d}"
    );
}

#[sqlx::test]
async fn pilihan_balasan_tidak_hilang(db: PgPool) {
    let t = toko(&db).await;
    let (satu, dua) = dua_terkirim(&db, &t).await;
    // Pilihan lama milik kasus yang sama.
    let lama = Uuid::nil().to_string();
    sqlx::query("UPDATE kasus SET jawaban = jsonb_build_object('balasan', jsonb_build_array($2)) WHERE id = $1")
        .bind(satu)
        .bind(&lama)
        .execute(&db)
        .await
        .unwrap();
    balas(&t, satu, "setuju").await;
    tafsirkan(&t, satu, "keberatan_disetujui").await;
    let pilih = pilihan(&t, satu, true).await;
    ok(&t, "POST", &format!("/api/kasus/{satu}/jawab"), pilih).await;
    let pertama: Uuid = sqlx::query_scalar(
        "SELECT id FROM keputusan WHERE ruang_id = $1 AND aktif AND jenis = 'keberatan_disetujui'",
    )
    .bind(t.id)
    .fetch_one(&db)
    .await
    .unwrap();

    balas(&t, dua, "setuju").await;
    tafsirkan(&t, dua, "keberatan_disetujui").await;
    let pilih = pilihan(&t, dua, true).await;
    let d = ok(&t, "POST", &format!("/api/kasus/{dua}/jawab"), pilih).await;
    assert_eq!(d["status"], "dijanjikan");
    let jumlah: i32 = sqlx::query_scalar(
        "SELECT jsonb_array_length(jawaban->'balasan') FROM kasus WHERE id = $1",
    )
    .bind(dua)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(jumlah, 1);

    // Koreksi memberi keputusan baris baru; pilihannya menempel pada pesannya.
    let rute = format!("/api/keputusan/{pertama}/koreksi");
    ok(&t, "POST", &rute, json!({ "jenis": "keberatan_ditolak" })).await;
    let d = lihat(&t, dua).await;
    assert_eq!(d["status"], "dijanjikan", "{d}");
    let milik: String = sqlx::query_scalar("SELECT jawaban->>'balasan' FROM kasus WHERE id = $1")
        .bind(satu)
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(milik.starts_with('[') && milik.contains(&lama), "{milik}");
}

#[sqlx::test]
async fn dua_balasan_berlawanan_ditanyakan(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    balas(&t, id, "tolak").await;
    balas(&t, id, "setuju").await;
    // Keduanya jelas sebelum sempat disinkronkan.
    // Yang "ditolak" dikoreksi lebih dulu, supaya dialah yang ditanyakan lagi (yang tertua).
    let dua: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, kutipan FROM keputusan WHERE ruang_id = $1 AND kutipan LIKE 'Keberatan%'
         ORDER BY kutipan DESC",
    )
    .bind(t.id)
    .fetch_all(&db)
    .await
    .unwrap();
    // Satu transaksi per koreksi, seperti dua permintaan: urutan waktunya harus tegas.
    for (keputusan, kutipan) in dua {
        let arti = if kutipan.contains("ditolak") {
            "keberatan_ditolak"
        } else {
            "keberatan_disetujui"
        };
        let mut tx = db.begin().await.unwrap();
        db::pesan::koreksi(&mut tx, t.id, keputusan, arti, None, None)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    let r = ruang(&db, t.id).await;
    let mut tx = db.begin().await.unwrap();
    kasus::sinkron(&mut tx, &r).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(lihat(&t, id).await["status"], "terkirim");
    // Arti yang sama untuk keduanya menyelesaikannya.
    tafsirkan(&t, id, "keberatan_disetujui").await;
    assert_eq!(lihat(&t, id).await["status"], "dijanjikan");
}

#[sqlx::test]
async fn cairkan_hanya_sisanya(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    unggah(&db, &t, &[("Pengembalian ongkir retur", 953_000.0)]).await;
    cairkan(&t, id).await;
    assert_eq!(lihat(&t, id).await["status"], "kembali");
    let jumlah: i64 = sqlx::query_scalar(
        "SELECT a.jumlah FROM penyesuaian a JOIN laporan l ON l.id = a.laporan_id
         WHERE a.ruang_id = $1 AND l.nama LIKE 'pencairan%'",
    )
    .bind(t.id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(jumlah, 1_000_000);
}

#[sqlx::test]
async fn letak_uang_menurut_jenis(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    let baris = [
        ("Pengembalian ongkir retur", 1_953_000.0),
        ("Pengembalian biaya administrasi", 5_000.0),
    ];
    unggah(&db, &t, &baris).await;
    let d = lihat(&t, id).await;
    assert_eq!(d["status"], "kembali");
    let sebab = d["riwayat"].as_array().unwrap().last().unwrap()["sebab"].to_string();
    assert!(sebab.contains("sheet Adjustment baris 2"), "{sebab}");
}

/// Jawaban atas "Balasan ini untuk yang mana?".
async fn pilihan(t: &Toko, kasus: Uuid, ini: bool) -> Value {
    let id = lihat(t, kasus).await["pertanyaan"]["keputusan_id"].clone();
    json!({ "balasan_ini": ini, "keputusan_id": id })
}

#[sqlx::test]
async fn balasan_yang_dipilih_untuk_tagihan_lain_tidak_menjawab(db: PgPool) {
    let t = toko(&db).await;
    let (satu, dua) = dua_terkirim(&db, &t).await;
    balas(&t, satu, "setuju").await;
    tafsirkan(&t, satu, "keberatan_disetujui").await;
    // Dipilih untuk yang kedua: potongan pesanan ini milik yang pertama, jadi suratnya bisa disusun.
    let pilih = pilihan(&t, dua, true).await;
    ok(&t, "POST", &format!("/api/kasus/{dua}/jawab"), pilih).await;
    maju(&t, 15).await;
    assert_eq!(lihat(&t, satu).await["status"], "tanpa_jawaban");
    assert_eq!(susun(&db, &t, satu).await.versi, 2);
}

#[sqlx::test]
async fn balasan_bukan_untuk_tagihan_ini_disimpan(db: PgPool) {
    let t = toko(&db).await;
    let (satu, dua) = dua_terkirim(&db, &t).await;
    balas(&t, satu, "setuju").await;
    tafsirkan(&t, satu, "keberatan_disetujui").await;
    let tolak = pilihan(&t, satu, false).await;
    let d = ok(&t, "POST", &format!("/api/kasus/{satu}/jawab"), tolak).await;
    assert_eq!(
        (&d["status"], &d["pertanyaan"]),
        (&json!("terkirim"), &Value::Null)
    );
    // Tagihan satunya tetap ditanya; pesannya tidak pindah sendiri.
    assert_eq!(lihat(&t, dua).await["pertanyaan"]["cara"], "pilih_kasus");
    maju(&t, 15).await;
    assert_eq!(lihat(&t, satu).await["status"], "tanpa_jawaban");
}

#[sqlx::test]
async fn balasan_ini_harus_menunjuk_yang_ditanyakan(db: PgPool) {
    let t = toko(&db).await;
    let (satu, _) = dua_terkirim(&db, &t).await;
    balas(&t, satu, "setuju").await;
    tafsirkan(&t, satu, "keberatan_disetujui").await;
    let rute = format!("/api/kasus/{satu}/jawab");
    for ini in [true, false] {
        let lain = json!({ "balasan_ini": ini, "keputusan_id": Uuid::nil().to_string() });
        let (kode, b) = minta(&t, "POST", &rute, lain).await;
        assert_eq!((kode, &b["kode"]), (409, &json!("status_tidak_sah")), "{b}");
        let (kode, _) = minta(&t, "POST", &rute, json!({ "balasan_ini": ini })).await;
        assert_eq!(kode, 400);
    }
    assert_eq!(lihat(&t, satu).await["status"], "terkirim");
}

#[sqlx::test]
async fn sisa_yang_tidak_terhitung_tidak_memakai_angka_lama(db: PgPool) {
    let t = toko(&db).await;
    let id = terkirim(&db, &t, "SIM-1001").await;
    maju(&t, 15).await;
    sqlx::query(
        "UPDATE pesanan SET total_cocok = false WHERE ruang_id = $1 AND nomor = 'SIM-1001'",
    )
    .bind(t.id)
    .execute(&db)
    .await
    .unwrap();
    let (kode, _, isi) = berkas(&t, id).await;
    assert_eq!(kode, 200);
    assert!(
        isi.contains("Sisa tagihan saat ini: belum bisa dihitung, periksa laporan\n"),
        "{isi}"
    );
    let badan = json!({ "kasus_id": id.to_string() });
    let (kode, b) = minta(&t, "POST", "/api/simulasi/cairkan", badan).await;
    assert_eq!(kode, 409, "{b}");
    assert!(
        b["pesan"].as_str().unwrap().contains("belum bisa dihitung"),
        "{b}"
    );
}

#[sqlx::test]
async fn berkas_memuat_semua_uang_masuk(db: PgPool) {
    let t = toko(&db).await;
    let nomor: String = sqlx::query_scalar(
        "SELECT p.nomor FROM kasus k JOIN pesanan p ON p.id = k.pesanan_id
         WHERE k.ruang_id = $1 AND k.jenis = 'klaim_belum_cair' AND k.status = 'siap'
         ORDER BY p.nomor LIMIT 1",
    )
    .bind(t.id)
    .fetch_one(&db)
    .await
    .unwrap();
    let id = terkirim(&db, &t, &nomor).await;
    maju(&t, 15).await;
    sqlx::query(
        "INSERT INTO komponen (ruang_id, laporan_id, pesanan_id, sheet, baris, nama, jumlah)
         SELECT $1, l.id, p.id, 'Income', 91, 'Kompensasi', 1000 FROM laporan l, pesanan p
         WHERE l.ruang_id = $1 AND p.ruang_id = $1 AND p.nomor = $2
         ORDER BY l.sampai DESC LIMIT 1",
    )
    .bind(t.id)
    .bind(&nomor)
    .execute(&db)
    .await
    .unwrap();
    // Yang pertama tanpa jenis; yang kedua berlabel potongan yang tidak ada di pesanan ini.
    for (baris, tipe, jumlah) in [(92, "Penyesuaian", 500), (93, "Selisih Ongkos Kirim", 700)] {
        sqlx::query(
            "INSERT INTO penyesuaian
               (ruang_id, laporan_id, nomor_pesanan, tanggal, tipe, jumlah, baris)
             SELECT $1, id, $2, '2026-12-27', $3, $4, $5 FROM laporan
             WHERE ruang_id = $1 ORDER BY sampai DESC LIMIT 1",
        )
        .bind(t.id)
        .bind(&nomor)
        .bind(tipe)
        .bind(jumlah)
        .bind(baris)
        .execute(&db)
        .await
        .unwrap();
    }
    let (kode, _, isi) = berkas(&t, id).await;
    assert_eq!(kode, 200);
    let baris = |n: &str| {
        isi.lines()
            .find(|l| l.contains("Uang masuk") && l.contains(n))
            .unwrap_or_else(|| panic!("{n}\n{isi}"))
    };
    assert!(
        baris("Rp1.000 (").contains("sheet Income, baris 91)"),
        "{isi}"
    );
    assert!(!baris("baris 91").contains("belum tentu"), "{isi}");
    assert!(
        baris("baris 92").ends_with("belum tentu untuk tagihan ini"),
        "{isi}"
    );
    assert!(
        baris("baris 93").ends_with("kelebihan kredit untuk tagihan lain"),
        "{isi}"
    );
}
