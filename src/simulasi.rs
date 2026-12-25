//! Toko contoh (TRD bagian 9). Semua data rekaan.

use crate::{db, galat::Galat};
use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

pub const HARI_INI: NaiveDate = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();

// Berkasnya dibuat bin/contoh.
const BERKAS: [(&str, &[u8]); 3] = [
    (
        "penghasilan-agustus-september.xlsx",
        include_bytes!("../contoh/penghasilan-agustus-september.xlsx"),
    ),
    (
        "penghasilan-desember.xlsx",
        include_bytes!("../contoh/penghasilan-desember.xlsx"),
    ),
    ("pesanan.xlsx", include_bytes!("../contoh/pesanan.xlsx")),
];

const PESAN: [(&str, &str); 8] = [
    (
        "2026-12-15",
        "Banding Anda untuk SIM-1001 disetujui. Klaim pembeli ditolak dan ongkir retur tidak dibebankan kepada Penjual.",
    ),
    (
        "2026-12-08",
        "Klaim paket hilang SIM-1002 disetujui sebesar Rp4.264.650. Dana masuk dalam 3-7 hari kerja.",
    ),
    (
        "2026-12-14",
        "Banding Anda untuk SIM-1005 ditolak karena bukti kondisi barang sebelum dikirim tidak dilampirkan.",
    ),
    ("2026-12-12", "Banding Anda untuk SIM-1006 disetujui."),
    (
        "2026-12-18",
        "Setelah peninjauan ulang, banding Anda untuk SIM-1006 ditolak. Dana dikembalikan kepada pembeli.",
    ),
    (
        "2026-12-17",
        "Kabar baik! Untuk kasus SIM-1008 kami berpihak kepada toko Anda.",
    ),
    (
        "2026-12-19",
        "Mohon maaf atas ketidaknyamanannya. Laporan SIM-1010 sudah kami teruskan ke tim terkait dan akan diprioritaskan.",
    ),
    (
        "2026-12-22",
        "Klaim barang rusak SIM-1015 disetujui sebesar Rp320.000. Dana masuk dalam 3-7 hari kerja.",
    ),
];

/// Mengganti seluruh isi ruang dengan toko contoh. `ai_nusd` sengaja tidak disentuh.
pub async fn isi_toko_contoh(tx: &mut PgConnection, ruang_id: Uuid) -> Result<(), Galat> {
    // kiriman lebih dulu: izin yang sudah dipakai tidak terhapus berantai.
    for hapus in [
        "DELETE FROM kiriman WHERE ruang_id = $1",
        "DELETE FROM kasus WHERE ruang_id = $1",
        "DELETE FROM jalan WHERE ruang_id = $1",
        "DELETE FROM dokumen WHERE ruang_id = $1",
        "DELETE FROM berkas WHERE ruang_id = $1",
        "DELETE FROM laporan WHERE ruang_id = $1",
        "DELETE FROM pesanan WHERE ruang_id = $1",
    ] {
        sqlx::query(hapus).bind(ruang_id).execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE ruang SET mode = 'contoh', hari_simulasi = $2 WHERE id = $1")
        .bind(ruang_id)
        .bind(HARI_INI)
        .execute(&mut *tx)
        .await?;
    for (nama, isi) in BERKAS {
        // Berkas bawaan sangat kecil, jadi diurai di dalam transaksi tidak masalah.
        let berkas = db::laporan::baca(isi).await?;
        db::laporan::simpan(tx, ruang_id, nama, berkas).await?;
    }
    let tanggal: Vec<NaiveDate> = PESAN.iter().filter_map(|p| p.0.parse().ok()).collect();
    sqlx::query(
        "INSERT INTO dokumen (ruang_id, asal, tanggal, teks)
         SELECT $1, 'contoh', * FROM UNNEST($2::date[], $3::text[])",
    )
    .bind(ruang_id)
    .bind(tanggal)
    .bind(PESAN.map(|p| p.1).to_vec())
    .execute(tx)
    .await?;
    Ok(())
}
