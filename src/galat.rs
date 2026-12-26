use crate::laporan::GalatLaporan;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

#[derive(Debug, Clone, Copy)]
pub enum Galat {
    BerkasBukanXlsx,
    KolomHilang(&'static str),
    AngkaSalah,
    MasukanSalah,
    /// Narasi surat ditolak saringan; isinya sebab untuk penjual.
    NarasiDitolak(&'static str),
    TidakAda,
    MetodeSalah,
    AsalDitolak,
    SuratBerubah,
    SudahTerkirim,
    AgenSedangJalan,
    JalanDiganti,
    StatusTidakSah,
    SisaTidakDiketahui,
    LaporanGanda,
    RuangDihapus,
    BerkasTerlaluBesar,
    KolomTerlaluBanyak,
    RuangPenuh(&'static str),
    RuangBerisiData,
    LaporanTerpakai,
    GambarBelumTerbaca,
    TerlaluSering,
    /// Kuota AI per menit penuh; ditangani `putaran`, tidak pernah sampai ke peramban.
    AiPenuh(std::time::Duration),
    Gangguan,
}

impl IntoResponse for Galat {
    fn into_response(self) -> Response {
        use Galat::*;
        use StatusCode as S;
        let teks;
        let (status, kode, pesan) = match self {
            BerkasBukanXlsx => (
                S::BAD_REQUEST,
                "berkas_bukan_xlsx",
                "Berkas ini bukan .xlsx. Unduh laporan dari Seller Centre sebagai .xlsx, lalu unggah lagi.",
            ),
            KolomHilang(kolom) => {
                teks = format!(
                    "Kolom \"{kolom}\" tidak ditemukan. Unduh ulang laporan dari Seller Centre, lalu unggah lagi."
                );
                (S::BAD_REQUEST, "kolom_hilang", teks.as_str())
            }
            AngkaSalah => (
                S::BAD_REQUEST,
                "angka_salah",
                "Ada angka yang tidak bisa dibaca.",
            ),
            MasukanSalah => (S::BAD_REQUEST, "masukan_salah", "Isian belum benar."),
            NarasiDitolak(pesan) => (S::BAD_REQUEST, "masukan_salah", pesan),
            TidakAda => (S::NOT_FOUND, "tidak_ada", "Data tidak ditemukan."),
            MetodeSalah => (S::METHOD_NOT_ALLOWED, "tidak_ada", "Data tidak ditemukan."),
            AsalDitolak => (
                S::FORBIDDEN,
                "asal_ditolak",
                "Permintaan ini ditolak. Muat ulang halaman, lalu coba lagi.",
            ),
            SuratBerubah => (
                S::CONFLICT,
                "surat_berubah",
                "Surat ini sudah diubah. Tinjau versi terbaru.",
            ),
            SudahTerkirim => (S::CONFLICT, "sudah_terkirim", "Surat ini sudah dikirim."),
            AgenSedangJalan => (
                S::CONFLICT,
                "agen_sedang_jalan",
                "AI masih bekerja. Tunggu sebentar.",
            ),
            JalanDiganti => (
                S::CONFLICT,
                "jalan_diganti",
                "Pemeriksaan ini diganti yang lebih baru.",
            ),
            StatusTidakSah => (
                S::CONFLICT,
                "status_tidak_sah",
                "Kasus ini tidak bisa diubah seperti itu.",
            ),
            SisaTidakDiketahui => (
                S::CONFLICT,
                "status_tidak_sah",
                "Sisa tagihan belum bisa dihitung. Periksa laporan dulu.",
            ),
            LaporanGanda => (S::CONFLICT, "laporan_ganda", "Laporan ini sudah masuk."),
            RuangDihapus => (S::GONE, "ruang_dihapus", "Data ini sudah dihapus otomatis."),
            BerkasTerlaluBesar => (
                S::PAYLOAD_TOO_LARGE,
                "berkas_terlalu_besar",
                "Berkas terlalu besar. Unduh per minggu, lalu unggah satu per satu.",
            ),
            KolomTerlaluBanyak => (
                S::PAYLOAD_TOO_LARGE,
                "berkas_terlalu_besar",
                "Kolomnya terlalu banyak. Unggah laporan asli dari Seller Centre tanpa kolom tambahan.",
            ),
            RuangPenuh(pesan) => (S::PAYLOAD_TOO_LARGE, "berkas_terlalu_besar", pesan),
            RuangBerisiData => (
                S::CONFLICT,
                "status_tidak_sah",
                "Ruang ini berisi datamu. Hapus data dulu untuk memakai toko contoh.",
            ),
            LaporanTerpakai => (
                S::CONFLICT,
                "status_tidak_sah",
                "Laporan ini jadi bukti kasus yang sudah ditagih, jadi tidak bisa dihapus.",
            ),
            GambarBelumTerbaca => (
                S::BAD_REQUEST,
                "masukan_salah",
                "Gambar belum bisa dibaca. Salin teks pesannya, lalu tempel di sini.",
            ),
            TerlaluSering | AiPenuh(_) => (
                S::TOO_MANY_REQUESTS,
                "terlalu_sering",
                "Terlalu sering. Coba lagi nanti.",
            ),
            Gangguan => (
                S::INTERNAL_SERVER_ERROR,
                "gangguan",
                "Ada gangguan. Coba lagi.",
            ),
        };
        (
            status,
            Json(serde_json::json!({ "kode": kode, "pesan": pesan })),
        )
            .into_response()
    }
}

impl From<GalatLaporan> for Galat {
    fn from(e: GalatLaporan) -> Self {
        match e {
            GalatLaporan::BukanXlsx => Galat::BerkasBukanXlsx,
            GalatLaporan::TerlaluBesar => Galat::BerkasTerlaluBesar,
            GalatLaporan::TerlaluBanyakKolom => Galat::KolomTerlaluBanyak,
            GalatLaporan::KolomHilang(kolom) => Galat::KolomHilang(kolom),
        }
    }
}

impl From<sqlx::Error> for Galat {
    fn from(e: sqlx::Error) -> Self {
        eprintln!("database: {e}");
        Galat::Gangguan
    }
}
