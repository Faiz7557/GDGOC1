use sqlx::{AssertSqlSafe, PgPool, raw_sql};

const A: &str = "00000000-0000-0000-0000-00000000000a";
const B: &str = "00000000-0000-0000-0000-00000000000b";

// Satu baris di setiap tabel milik ruang A, ditambah ruang B yang kosong.
const ISI: &str = r#"
INSERT INTO ruang (id, sidik_token) VALUES
  ('00000000-0000-0000-0000-00000000000a', sha256('a')),
  ('00000000-0000-0000-0000-00000000000b', sha256('b'));
INSERT INTO laporan (id, ruang_id, jenis, nama, sidik) VALUES
  ('10000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-00000000000a', 'penghasilan', 'uji.xlsx', sha256('x'));
INSERT INTO pesanan (id, ruang_id, nomor) VALUES
  ('20000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-00000000000a', 'UJI-1');
INSERT INTO komponen (ruang_id, laporan_id, pesanan_id, nama, jumlah, sheet, baris) VALUES
  ('00000000-0000-0000-0000-00000000000a', '10000000-0000-0000-0000-000000000000', '20000000-0000-0000-0000-000000000000', 'Biaya', -1000, 'Income', 2);
INSERT INTO penyesuaian (ruang_id, laporan_id, tipe, jumlah, baris) VALUES
  ('00000000-0000-0000-0000-00000000000a', '10000000-0000-0000-0000-000000000000', 'UJI', 500, 2);
INSERT INTO selisih_ongkir (ruang_id, laporan_id, pesanan_id, estimasi, aktual, baris) VALUES
  ('00000000-0000-0000-0000-00000000000a', '10000000-0000-0000-0000-000000000000', '20000000-0000-0000-0000-000000000000', 1, 2, 2);
INSERT INTO dokumen (id, ruang_id, asal, teks, tanggal) VALUES
  ('30000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-00000000000a', 'contoh', 'uji', '2026-12-26');
INSERT INTO keputusan (ruang_id, dokumen_id, nomor_pesanan, jenis, tanggal, kutipan, dibaca_oleh) VALUES
  ('00000000-0000-0000-0000-00000000000a', '30000000-0000-0000-0000-000000000000', 'UJI-1', 'tidak_jelas', '2026-12-26', 'uji', 'aturan');
INSERT INTO berkas (ruang_id, jenis, mime, isi) VALUES
  ('00000000-0000-0000-0000-00000000000a', 'lainnya', 'image/png', 'x');
INSERT INTO kasus (id, ruang_id, pesanan_id, jenis, status, nominal, jalur) VALUES
  ('40000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-00000000000a', '20000000-0000-0000-0000-000000000000', 'selisih_ongkir', 'siap', 1000, 'klaim_ongkir');
INSERT INTO bukti (ruang_id, kasus_id, aturan) VALUES
  ('00000000-0000-0000-0000-00000000000a', '40000000-0000-0000-0000-000000000000', 'uji');
INSERT INTO surat (id, ruang_id, kasus_id, versi, jenis, narasi, isi, nominal, sidik, ditulis_oleh) VALUES
  ('50000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-00000000000a', '40000000-0000-0000-0000-000000000000', 1, 'pertama', 'uji', 'uji', 1000, sha256('s'), 'templat');
INSERT INTO persetujuan (id, ruang_id, surat_id, sidik) VALUES
  ('60000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-00000000000a', '50000000-0000-0000-0000-000000000000', sha256('s'));
INSERT INTO kiriman (ruang_id, surat_id, persetujuan_id, cara, tanggal, batas_tanggapan) VALUES
  ('00000000-0000-0000-0000-00000000000a', '50000000-0000-0000-0000-000000000000', '60000000-0000-0000-0000-000000000000', 'sendiri', '2026-12-28', '2027-01-19');
INSERT INTO peristiwa (ruang_id, kasus_id, ke, pelaku) VALUES
  ('00000000-0000-0000-0000-00000000000a', '40000000-0000-0000-0000-000000000000', 'siap', 'sistem');
INSERT INTO jalan (id, ruang_id, jenis, perintah) VALUES
  ('70000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-00000000000a', 'periksa', 'uji');
INSERT INTO langkah (ruang_id, jalan_id, nomor, judul) VALUES
  ('00000000-0000-0000-0000-00000000000a', '70000000-0000-0000-0000-000000000000', 1, 'uji');
INSERT INTO pemakaian_ai (ruang_id, tujuan, model, token_masuk, token_cache, token_keluar, biaya, milidetik) VALUES
  ('00000000-0000-0000-0000-00000000000a', 'baca', 'uji', 1, 0, 1, 1, 1);
"#;

async fn isi(db: &PgPool) {
    raw_sql(ISI).execute(db).await.unwrap();
}

async fn kunci_asing_ditolak(db: &PgPool, sql: String, kunci: &str) {
    let galat = raw_sql(AssertSqlSafe(sql)).execute(db).await.unwrap_err();
    let galat = galat.as_database_error().expect("galat database");
    assert_eq!(galat.code().as_deref(), Some(KUNCI_ASING));
    assert_eq!(galat.constraint(), Some(kunci));
}

async fn kode_galat(db: &PgPool, sql: String) -> String {
    let galat = raw_sql(AssertSqlSafe(sql)).execute(db).await.unwrap_err();
    let galat = galat.as_database_error().expect("galat database");
    galat.code().unwrap().into_owned()
}

const KUNCI_ASING: &str = "23503";
const UNIK: &str = "23505";

#[sqlx::test]
async fn komponen_lintas_ruang_ditolak(db: PgPool) {
    isi(&db).await;
    // Ruang B punya laporan dan pesanan sendiri, supaya tiap kunci asing diuji sendirian.
    raw_sql(AssertSqlSafe(format!(
        "INSERT INTO laporan (id, ruang_id, jenis, nama, sidik) VALUES
           ('10000000-0000-0000-0000-00000000000b', '{B}', 'penghasilan', 'uji.xlsx', sha256('x'));
         INSERT INTO pesanan (id, ruang_id, nomor) VALUES
           ('20000000-0000-0000-0000-00000000000b', '{B}', 'UJI-2')"
    )))
    .execute(&db)
    .await
    .unwrap();
    for (laporan, pesanan, kunci) in [
        ("0", "b", "komponen_ruang_id_laporan_id_fkey"),
        ("b", "0", "komponen_ruang_id_pesanan_id_fkey"),
    ] {
        let sql = format!(
            "INSERT INTO komponen (ruang_id, laporan_id, pesanan_id, nama, jumlah, sheet, baris)
             VALUES ('{B}', '10000000-0000-0000-0000-00000000000{laporan}',
                     '20000000-0000-0000-0000-00000000000{pesanan}', 'Lain', 1, 'Income', 3)"
        );
        kunci_asing_ditolak(&db, sql, kunci).await;
    }
}

#[sqlx::test]
async fn surat_tidak_bisa_diubah(db: PgPool) {
    isi(&db).await;
    let sql = "UPDATE surat SET isi = 'lain'".to_string();
    assert_eq!(kode_galat(&db, sql).await, "P0001");
}

#[sqlx::test]
async fn izin_untuk_sidik_lain_ditolak(db: PgPool) {
    isi(&db).await;
    raw_sql("DELETE FROM kiriman; DELETE FROM persetujuan")
        .execute(&db)
        .await
        .unwrap();
    let sql = format!(
        "INSERT INTO persetujuan (ruang_id, surat_id, sidik)
         VALUES ('{A}', '50000000-0000-0000-0000-000000000000', sha256('lain'))"
    );
    assert_eq!(kode_galat(&db, sql).await, KUNCI_ASING);
}

#[sqlx::test]
async fn kirim_tanpa_izin_ditolak(db: PgPool) {
    isi(&db).await;
    raw_sql(AssertSqlSafe(format!(
        "DELETE FROM kiriman;
         INSERT INTO surat (id, ruang_id, kasus_id, versi, jenis, narasi, isi, nominal, sidik, ditulis_oleh)
         VALUES ('50000000-0000-0000-0000-000000000002', '{A}', '40000000-0000-0000-0000-000000000000',
                 2, 'pertama', 'uji', 'uji', 1000, sha256('s2'), 'templat')"
    )))
    .execute(&db)
    .await
    .unwrap();
    // Izin yang tidak ada, lalu izin sah yang diberikan untuk surat lain.
    for (surat, izin) in [
        ("50000000-0000-0000-0000-000000000000", "gen_random_uuid()"),
        (
            "50000000-0000-0000-0000-000000000002",
            "'60000000-0000-0000-0000-000000000000'",
        ),
    ] {
        let sql = format!(
            "INSERT INTO kiriman (ruang_id, surat_id, persetujuan_id, cara, tanggal, batas_tanggapan)
             VALUES ('{A}', '{surat}', {izin}, 'sendiri', '2026-12-28', '2027-01-19')"
        );
        kunci_asing_ditolak(&db, sql, "kiriman_ruang_id_persetujuan_id_surat_id_fkey").await;
    }
}

#[sqlx::test]
async fn kirim_dua_kali_ditolak(db: PgPool) {
    isi(&db).await;
    let sql = "INSERT INTO kiriman (ruang_id, surat_id, persetujuan_id, cara, tanggal, batas_tanggapan)
               SELECT ruang_id, surat_id, persetujuan_id, cara, tanggal, batas_tanggapan FROM kiriman";
    assert_eq!(kode_galat(&db, sql.to_string()).await, UNIK);
}

#[sqlx::test]
async fn izin_terpakai_tidak_bisa_dicabut(db: PgPool) {
    isi(&db).await;
    let sql = "DELETE FROM persetujuan".to_string();
    assert_eq!(kode_galat(&db, sql).await, KUNCI_ASING);
}

#[sqlx::test]
async fn dua_jalan_aktif_ditolak(db: PgPool) {
    isi(&db).await;
    let sql =
        format!("INSERT INTO jalan (ruang_id, jenis, perintah) VALUES ('{A}', 'kawal', 'uji')");
    assert_eq!(kode_galat(&db, sql).await, UNIK);
}

#[sqlx::test]
async fn hapus_ruang_tanpa_sisa(db: PgPool) {
    isi(&db).await;
    // Daftar tabel dibaca dari katalog, supaya tabel baru tidak lolos dari uji ini.
    let tabel: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.columns
         WHERE table_schema = 'public' AND column_name = 'ruang_id' AND table_name <> 'pemakaian_ai'",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(tabel.len(), 16);
    let hitung = async |nama: &str| -> i64 {
        sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {nama}")))
            .fetch_one(&db)
            .await
            .unwrap()
    };
    for t in &tabel {
        assert_eq!(hitung(t).await, 1, "{t} harus terisi sebelum dihapus");
    }

    raw_sql(AssertSqlSafe(format!("DELETE FROM ruang WHERE id = '{A}'")))
        .execute(&db)
        .await
        .unwrap();

    for t in &tabel {
        assert_eq!(hitung(t).await, 0, "{t} masih berisi");
    }
    assert_eq!(hitung("pemakaian_ai WHERE ruang_id IS NULL").await, 1);
    assert_eq!(hitung("anggaran_ai").await, 1);
}
