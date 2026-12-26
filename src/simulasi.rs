//! Toko contoh (TRD bagian 9) dan platform tiruan. Semua data rekaan.

use crate::{db, galat::Galat, uang::Rupiah};
use chrono::NaiveDate;
use rust_xlsxwriter::{Workbook, XlsxError};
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

/// Balasan platform tiruan. Artinya ditentukan Pembaca, bukan oleh pilihan di panel simulasi.
pub fn pesan_balasan(jenis: &str, nomor: &str) -> Option<String> {
    Some(match jenis {
        "setuju" => format!("Keberatan Anda untuk {nomor} disetujui."),
        "tolak" => format!("Keberatan Anda untuk {nomor} ditolak."),
        "minta_bukti" => {
            format!("Mohon kirimkan foto kondisi barang untuk keberatan Anda atas pesanan {nomor}.")
        }
        _ => return None,
    })
}

/// Laporan penghasilan berisi satu penyesuaian: uang tagihan ini masuk.
pub fn laporan_pencairan(
    jenis: &str,
    nomor: Option<&str>,
    nominal: Rupiah,
    tanggal: NaiveDate,
) -> Result<Vec<u8>, Galat> {
    // Teksnya yang menentukan kredit ini milik potongan yang mana (R30).
    let tipe = match jenis {
        "banding_menang" => "Pengembalian ongkir retur",
        "pesanan_gagal" => "Pengembalian biaya administrasi",
        "klaim_belum_cair" => "Kompensasi klaim",
        "selisih_ongkir" => "Selisih ongkos kirim",
        _ => "Pengembalian PPh 22",
    };
    let hari = tanggal.to_string();
    let buat = || -> Result<Vec<u8>, XlsxError> {
        let mut buku = Workbook::new();
        let ringkas = buku.add_worksheet().set_name("Summary")?;
        ringkas.write_row(0, 0, ["Dari", &hari])?;
        ringkas.write_row(1, 0, ["ke", &hari])?;
        let penghasilan = buku.add_worksheet().set_name("Income")?;
        penghasilan.write_row(0, 0, ["No. Pesanan", "Total Penghasilan"])?;
        let sesuai = buku.add_worksheet().set_name("Adjustment")?;
        let judul = [
            "No.",
            "Tanggal Penyesuaian",
            "Tipe Penyesuaian",
            "Alasan",
            "Biaya Penyesuaian",
            "No. Pesanan",
        ];
        sesuai.write_row(0, 0, judul)?;
        sesuai.write_row(1, 0, ["1", &hari, tipe, "Simulasi pencairan"])?;
        sesuai.write_number(1, 4, nominal.0 as f64)?;
        sesuai.write_string(1, 5, nomor.unwrap_or(""))?;
        buku.save_to_buffer()
    };
    buat().map_err(|e| {
        eprintln!("laporan simulasi: {e}");
        Galat::Gangguan
    })
}
