mod bersama;

use axum::{Router, http::HeaderMap};
use bersama::{RAHASIA, keadaan, minta_lengkap};
use penagih_hak::{Keadaan, aplikasi};
use serde_json::Value;
use sqlx::{AssertSqlSafe, PgPool};

const HOST: (&str, &str) = ("host", "app.test");
const ASAL: (&str, &str) = ("origin", "https://app.test");

fn set_cookie(header: &HeaderMap) -> &str {
    header.get("set-cookie").map_or("", |v| v.to_str().unwrap())
}

async fn get_ruang(app: &Router, cookie: &str) -> (u16, HeaderMap, Value) {
    minta_lengkap(app.clone(), "GET", "/api/ruang", &[("cookie", cookie)], "").await
}

/// Ruang baru; balasan berupa pasangan "ruang=<token>".
async fn ruang_baru(app: &Router) -> String {
    let (kode, header, _) = get_ruang(app, "").await;
    assert_eq!(kode, 200);
    set_cookie(&header).split(';').next().unwrap().to_string()
}

async fn jumlah_ruang(db: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ruang")
        .fetch_one(db)
        .await
        .unwrap()
}

async fn kedaluwarsakan(db: &PgPool) {
    sqlx::query("UPDATE ruang SET kedaluwarsa = now() - interval '1 second'")
        .execute(db)
        .await
        .unwrap();
}

#[sqlx::test]
async fn cookie_membuat_satu_ruang(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let (kode, header, badan) = get_ruang(&app, "").await;
    assert_eq!(kode, 200);
    assert_eq!(badan["mode"], "kosong");
    assert_eq!(badan["hari_ini"].as_str().unwrap().len(), 10);
    assert!(badan["kedaluwarsa"].is_string());
    let cookie = set_cookie(&header).to_string();
    for bagian in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/"] {
        assert!(cookie.contains(bagian), "{cookie}");
    }
    assert_eq!(header["x-content-type-options"], "nosniff");
    assert_eq!(header["referrer-policy"], "no-referrer");
    assert_eq!(
        header["content-security-policy"],
        "default-src 'self'; img-src 'self' data: blob:; frame-ancestors 'none'"
    );

    let pasangan = cookie.split(';').next().unwrap();
    // Cookie lain dari situs yang sama tidak boleh mengganggu.
    let (kode, header, kedua) = get_ruang(&app, &format!("lain=1; {pasangan}")).await;
    assert_eq!(kode, 200);
    assert_eq!(set_cookie(&header), "");
    assert_eq!(kedua, badan);
    assert_eq!(jumlah_ruang(&db).await, 1);
}

#[sqlx::test]
async fn token_tidak_tersimpan(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let token = cookie.strip_prefix("ruang=").unwrap();
    assert_eq!(token.len(), 64);
    let (cocok, baris): (bool, String) = sqlx::query_as(
        "SELECT sidik_token = sha256(convert_to($1, 'UTF8')), ruang::text FROM ruang",
    )
    .bind(token)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(cocok);
    assert!(!baris.contains(token));
    assert_ne!(ruang_baru(&app).await, cookie);
}

#[sqlx::test]
async fn origin_asing_ditolak(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let cookie = ("cookie", cookie.as_str());
    let hapus = async |header: &[(&str, &str)]| {
        minta_lengkap(app.clone(), "DELETE", "/api/ruang", header, "").await
    };
    for header in [
        vec![cookie, HOST, ("origin", "https://jahat.test")],
        vec![cookie, HOST, ("origin", "https://app.test.jahat.test")],
        vec![cookie, HOST, ("origin", "null")],
        vec![cookie, HOST],
        vec![cookie, ASAL],
    ] {
        let (kode, balasan, badan) = hapus(&header).await;
        assert_eq!(kode, 403, "{header:?}");
        assert_eq!(badan["kode"], "asal_ditolak");
        assert_eq!(
            badan["pesan"],
            "Permintaan ini ditolak. Muat ulang halaman, lalu coba lagi."
        );
        assert_eq!(balasan["x-content-type-options"], "nosniff");
    }
    let (kode, _, _) = minta_lengkap(
        app.clone(),
        "POST",
        "/api/ruang",
        &[HOST, ("origin", "https://jahat.test")],
        "",
    )
    .await;
    assert_eq!(kode, 403);
    assert_eq!(jumlah_ruang(&db).await, 1);

    let (kode, header, _) = hapus(&[cookie, HOST, ASAL]).await;
    assert_eq!(kode, 200);
    assert!(set_cookie(&header).contains("Max-Age=0"));
    assert_eq!(jumlah_ruang(&db).await, 0);
}

#[sqlx::test]
async fn hapus_hanya_ruang_sendiri(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let punya_saya = ruang_baru(&app).await;
    let punya_lain = ruang_baru(&app).await;
    let palsu = format!("ruang={}", "0".repeat(64));
    let hapus = async |cookie: &str| {
        let header = [("cookie", cookie), HOST, ASAL];
        minta_lengkap(app.clone(), "DELETE", "/api/ruang", &header, "").await
    };
    let (kode, _, badan) = hapus("").await;
    assert_eq!((kode, badan["kode"].as_str()), (404, Some("tidak_ada")));
    let (kode, header, badan) = hapus(&palsu).await;
    assert_eq!((kode, badan["kode"].as_str()), (410, Some("ruang_dihapus")));
    assert!(set_cookie(&header).contains("Max-Age=0"));
    assert_eq!(hapus(&punya_saya).await.0, 200);
    assert_eq!(jumlah_ruang(&db).await, 1);
    assert_eq!(get_ruang(&app, &punya_lain).await.0, 200);
}

#[sqlx::test]
async fn ruang_kedaluwarsa(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    kedaluwarsakan(&db).await;
    let header = [("cookie", cookie.as_str()), HOST, ASAL];
    for metode in ["GET", "DELETE"] {
        let (kode, header, badan) =
            minta_lengkap(app.clone(), metode, "/api/ruang", &header, "").await;
        assert_eq!((kode, badan["kode"].as_str()), (410, Some("ruang_dihapus")));
        assert_eq!(badan["pesan"], "Data ini sudah dihapus otomatis.");
        assert!(set_cookie(&header).starts_with("ruang=;"));
        assert!(set_cookie(&header).contains("Max-Age=0"));
    }

    // Ruang baru orang lain menyapu yang kedaluwarsa; cookie lama tetap dijawab 410.
    ruang_baru(&app).await;
    assert_eq!(jumlah_ruang(&db).await, 1);
    let header = [("cookie", cookie.as_str()), HOST, ASAL];
    for metode in ["GET", "DELETE"] {
        let (kode, header, badan) =
            minta_lengkap(app.clone(), metode, "/api/ruang", &header, "").await;
        assert_eq!((kode, badan["kode"].as_str()), (410, Some("ruang_dihapus")));
        assert!(set_cookie(&header).contains("Max-Age=0"));
    }
}

#[sqlx::test]
async fn bersih_butuh_rahasia(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    ruang_baru(&app).await;
    kedaluwarsakan(&db).await;
    let bersih = async |app: Router, otorisasi: &str| {
        let header = [("authorization", otorisasi)];
        minta_lengkap(app, "GET", "/api/tugas/bersih", &header, "").await
    };
    let benar = format!("Bearer {RAHASIA}");
    for otorisasi in ["", "Bearer salah", "Bearer ", RAHASIA] {
        assert_eq!(bersih(app.clone(), otorisasi).await.0, 404, "{otorisasi}");
    }
    let kosong = aplikasi(Keadaan {
        cron_secret: "".into(),
        ..keadaan(db.clone())
    });
    assert_eq!(bersih(kosong, "Bearer ").await.0, 404);
    assert_eq!(jumlah_ruang(&db).await, 1);

    let (kode, _, badan) = bersih(app, &benar).await;
    assert_eq!((kode, badan["dihapus"].as_u64()), (200, Some(1)));
    assert_eq!(jumlah_ruang(&db).await, 0);
}

#[sqlx::test]
async fn batas_ruang_per_ip(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let dari = async |ip: &str| {
        let header = [("x-vercel-forwarded-for", ip)];
        minta_lengkap(app.clone(), "GET", "/api/ruang", &header, "").await
    };
    for _ in 0..30 {
        assert_eq!(dari("203.0.113.1").await.0, 200);
    }
    let (kode, _, badan) = dari("203.0.113.1").await;
    assert_eq!(
        (kode, badan["kode"].as_str()),
        (429, Some("terlalu_sering"))
    );
    assert_eq!(jumlah_ruang(&db).await, 30);
    assert_eq!(dari("203.0.113.2").await.0, 200);
}

// Di luar Vercel header IP ditulis klien sendiri, jadi tidak boleh membuka jatah baru.
#[sqlx::test]
async fn header_ip_diabaikan_di_luar_vercel(db: PgPool) {
    let app = aplikasi(Keadaan {
        di_vercel: false,
        ..keadaan(db)
    });
    for n in 0..31 {
        let ip = format!("203.0.113.{n}");
        let header = [("x-vercel-forwarded-for", ip.as_str())];
        let (kode, _, _) = minta_lengkap(app.clone(), "GET", "/api/ruang", &header, "").await;
        assert_eq!(kode, if n < 30 { 200 } else { 429 });
    }
}

#[sqlx::test]
async fn ruang_gagal_dibuat_tidak_memakan_jatah(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let ganti_nama = async |dari: &str, ke: &str| {
        let sql = format!("ALTER TABLE {dari} RENAME TO {ke}");
        sqlx::query(AssertSqlSafe(sql)).execute(&db).await.unwrap();
    };
    ganti_nama("ruang", "ruang_hilang").await;
    for _ in 0..30 {
        assert_eq!(get_ruang(&app, "").await.0, 500);
    }
    ganti_nama("ruang_hilang", "ruang").await;
    assert_eq!(get_ruang(&app, "").await.0, 200);
}

#[sqlx::test]
async fn balasan_api_tidak_disimpan_peramban(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (_, header, _) = get_ruang(&app, &cookie).await;
    assert_eq!(header["cache-control"], "no-store");
    kedaluwarsakan(&db).await;
    let (kode, header, _) = get_ruang(&app, &cookie).await;
    assert_eq!(
        (kode, &header["cache-control"]),
        (410, &"no-store".parse().unwrap())
    );
}

#[sqlx::test]
async fn jalan_pemeriksaan_terpisah_dari_kirim(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let cookie = ruang_baru(&app).await;
    let (_, _, badan) = get_ruang(&app, &cookie).await;
    assert!(badan["jalan_periksa"].is_null(), "{badan}");
    let periksa: String = sqlx::query_scalar(
        "INSERT INTO jalan (ruang_id, jenis, perintah, status, dibuat)
         SELECT id, 'periksa', 'x', 'selesai', now() - interval '1 minute' FROM ruang
         RETURNING id::text",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO jalan (ruang_id, jenis, perintah, status)
         SELECT id, 'kirim', 'x', 'selesai' FROM ruang",
    )
    .execute(&db)
    .await
    .unwrap();
    let (_, _, badan) = get_ruang(&app, &cookie).await;
    assert_eq!(badan["jalan"]["jenis"], "kirim", "{badan}");
    assert_eq!(
        badan["jalan_periksa"],
        serde_json::json!({ "id": periksa, "status": "selesai" }),
        "{badan}"
    );
}
