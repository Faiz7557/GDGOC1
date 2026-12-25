use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

#[derive(Debug, Clone, Copy)]
pub enum Galat {
    BerkasBukanXlsx,
    KolomHilang,
    AngkaSalah,
    MasukanSalah,
    TidakAda,
    MetodeSalah,
    AsalDitolak,
    SuratBerubah,
    SudahTerkirim,
    AgenSedangJalan,
    StatusTidakSah,
    LaporanGanda,
    RuangDihapus,
    BerkasTerlaluBesar,
    TerlaluSering,
    Gangguan,
}

impl IntoResponse for Galat {
    fn into_response(self) -> Response {
        use Galat::*;
        use StatusCode as S;
        let (status, kode, pesan) = match self {
            BerkasBukanXlsx => (
                S::BAD_REQUEST,
                "berkas_bukan_xlsx",
                "Berkas ini bukan .xlsx.",
            ),
            KolomHilang => (
                S::BAD_REQUEST,
                "kolom_hilang",
                "Ada kolom wajib yang tidak ditemukan.",
            ),
            AngkaSalah => (
                S::BAD_REQUEST,
                "angka_salah",
                "Ada angka yang tidak bisa dibaca.",
            ),
            MasukanSalah => (S::BAD_REQUEST, "masukan_salah", "Isian belum benar."),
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
            StatusTidakSah => (
                S::CONFLICT,
                "status_tidak_sah",
                "Kasus ini tidak bisa diubah seperti itu.",
            ),
            LaporanGanda => (
                S::CONFLICT,
                "laporan_ganda",
                "Laporan ini sudah pernah diunggah.",
            ),
            RuangDihapus => (S::GONE, "ruang_dihapus", "Data ini sudah dihapus otomatis."),
            BerkasTerlaluBesar => (
                S::PAYLOAD_TOO_LARGE,
                "berkas_terlalu_besar",
                "Berkas terlalu besar.",
            ),
            TerlaluSering => (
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

impl From<sqlx::Error> for Galat {
    fn from(e: sqlx::Error) -> Self {
        eprintln!("database: {e}");
        Galat::Gangguan
    }
}
