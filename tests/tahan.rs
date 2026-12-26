//! Gangguan dari luar: database putus di tengah aliran, dan jam yang mundur.
mod bersama;

use bersama::{keadaan, minta_lengkap};
use futures_util::StreamExt;
use penagih_hak::{
    Keadaan,
    agen::{
        dari_rekaman,
        putaran::{self, JenisJalan, Peristiwa},
    },
    aplikasi,
    rute::ruang::{Mode, Ruang},
    simulasi,
};
use sqlx::{AssertSqlSafe, PgPool, postgres::PgPoolOptions};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{net::TcpListener, net::TcpStream, task::JoinHandle};
use uuid::Uuid;

#[derive(Clone, Default)]
struct Sakelar(Arc<Mutex<(bool, Vec<JoinHandle<()>>)>>);

impl Sakelar {
    fn putus(&self) {
        let mut s = self.0.lock().unwrap();
        s.0 = true;
        s.1.drain(..).for_each(|t| t.abort());
    }

    fn sambung(&self) {
        self.0.lock().unwrap().0 = false;
    }
}

/// Pool uji yang lewat proxy, supaya sambungannya bisa diputus tanpa mematikan Postgres.
async fn lewat_proxy(db: &PgPool) -> (PgPool, Sakelar) {
    let asli = db.connect_options();
    let tujuan = format!("{}:{}", asli.get_host(), asli.get_port());
    let pendengar = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = pendengar.local_addr().unwrap().port();
    let sakelar = Sakelar::default();
    let s = sakelar.clone();
    tokio::spawn(async move {
        loop {
            let (mut masuk, _) = pendengar.accept().await.unwrap();
            let tujuan = tujuan.clone();
            let mut s = s.0.lock().unwrap();
            if s.0 {
                continue;
            }
            s.1.push(tokio::spawn(async move {
                let mut keluar = TcpStream::connect(tujuan).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut masuk, &mut keluar).await;
            }));
        }
    });
    let opsi = (*asli).clone().host("127.0.0.1").port(port);
    let pool = PgPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(Duration::from_secs(2))
        .connect_lazy_with(opsi);
    (pool, sakelar)
}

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

/// Menyambung `lanjut` sampai selesai; `saat` dipanggil untuk tiap peristiwa.
async fn sampai_selesai(k: &Keadaan, ruang: &Ruang, jalan: Uuid, mut saat: impl FnMut()) -> u32 {
    let mut gagal = 0;
    for _ in 0..200 {
        match putaran::lanjut(k, ruang, jalan).await {
            Ok(aliran) => {
                let mut aliran = std::pin::pin!(aliran);
                while let Some(p) = aliran.next().await {
                    saat();
                    match p {
                        Peristiwa::Selesai => return gagal,
                        Peristiwa::Galat(_) => gagal += 1,
                        _ => {}
                    }
                }
            }
            Err(_) => gagal += 1,
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("jalan tidak selesai");
}

/// Hasil kerja satu ruang: (langkah, surat, kasus).
async fn hasil(db: &PgPool, ruang: Uuid) -> (Vec<String>, i64, Vec<String>) {
    let langkah = sqlx::query_scalar(
        "SELECT coalesce(alat, '-') FROM langkah WHERE ruang_id = $1 ORDER BY nomor",
    )
    .bind(ruang)
    .fetch_all(db)
    .await
    .unwrap();
    let surat = sqlx::query_scalar("SELECT count(*) FROM surat WHERE ruang_id = $1")
        .bind(ruang)
        .fetch_one(db)
        .await
        .unwrap();
    let kasus = sqlx::query_scalar(
        "SELECT jenis || ':' || status || ':' || coalesce(nominal::text, '-')
         FROM kasus WHERE ruang_id = $1 ORDER BY 1",
    )
    .bind(ruang)
    .fetch_all(db)
    .await
    .unwrap();
    (langkah, surat, kasus)
}

#[sqlx::test]
async fn database_putus_10_detik_tidak_menggandakan_kerja(db: PgPool) {
    let mut k = keadaan(db.clone());
    k.otak = Arc::new(dari_rekaman(Some("1")).unwrap());
    let kontrol = contoh(&db).await;
    let j = putaran::mulai(&db, &kontrol, JenisJalan::Periksa, "Periksa.")
        .await
        .unwrap();
    assert_eq!(sampai_selesai(&k, &kontrol, j, || {}).await, 0);

    let (pool, sakelar) = lewat_proxy(&db).await;
    k.db = pool;
    let diuji = contoh(&db).await;
    let j = putaran::mulai(&db, &diuji, JenisJalan::Periksa, "Periksa.")
        .await
        .unwrap();
    let mut peristiwa = 0;
    let gagal = sampai_selesai(&k, &diuji, j, || {
        peristiwa += 1;
        if peristiwa == 2 {
            sakelar.putus();
            let s = sakelar.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(10)).await;
                s.sambung();
            });
        }
    })
    .await;
    assert!(gagal > 0, "gangguan tidak terasa");
    let (langkah, surat, kasus) = hasil(&db, diuji.id).await;
    let (l0, s0, k0) = hasil(&db, kontrol.id).await;
    assert_eq!((langkah, surat, kasus), (l0, s0, k0));
}

#[sqlx::test]
async fn jam_mundur_tidak_merusak_tenggat_dan_jeda(db: PgPool) {
    let app = aplikasi(keadaan(db.clone()));
    let (_, header, _) = minta_lengkap(app.clone(), "GET", "/api/ruang", &[], "").await;
    let cookie = header["set-cookie"].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_string();
    let header = [
        ("host", "app.test"),
        ("origin", "https://app.test"),
        ("cookie", cookie.as_str()),
    ];
    let (kode, _, _) = minta_lengkap(app.clone(), "POST", "/api/ruang/contoh", &header, "").await;
    assert_eq!(kode, 200);
    let lihat = async || {
        let (kode, _, isi) = minta_lengkap(app.clone(), "GET", "/api/ruang", &header, "").await;
        assert_eq!(kode, 200);
        isi
    };
    let sebelum = lihat().await;
    // Sesudah jam server mundur sehari, semua yang tersimpan tampak berasal dari masa depan.
    for tabel in [
        "UPDATE ruang SET dibuat = dibuat + interval '1 day', kedaluwarsa = kedaluwarsa + interval '1 day'",
        "UPDATE kasus SET dibuat = dibuat + interval '1 day'",
    ] {
        sqlx::query(AssertSqlSafe(tabel))
            .execute(&db)
            .await
            .unwrap();
    }
    let sesudah = lihat().await;
    assert_eq!(sebelum["kasus"], sesudah["kasus"]);
    assert_eq!(sebelum["hari_ini"], sesudah["hari_ini"]);
}
