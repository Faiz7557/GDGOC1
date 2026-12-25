//! Dasar aturan yang dikutip di surat, disimpan sebagai data beserta tanggal cek (PRD bagian 4).

use crate::aturan::Jenis;

#[derive(Debug, Copy, Clone)]
pub struct Dasar {
    pub teks: &'static str,
    pub sumber: &'static str,
    pub tautan: Option<&'static str>,
    pub dicek: &'static str,
}

const DICEK: &str = "2026-12-26";
const FAQ_RETUR: &str =
    "https://seller.shopee.co.id/edu/article/17055/faq-pengembalian-barang-dan-dana";

/// Dipakai untuk jalur `KeberatanPasal14`, apa pun jenis kasusnya.
pub const PASAL_14: Dasar = Dasar {
    teks: "Permendag 19/2026 Pasal 14 ayat (5) dan (6): penjual berhak keberatan tertulis atas biaya yang tidak disepakati, dan platform wajib menanggapi paling lambat 14 hari kerja.",
    sumber: "Permendag 19/2026 Pasal 14",
    tautan: Some("https://pasal.id/peraturan/permen/permendag-no-19-tahun-2026"),
    dicek: DICEK,
};

pub fn untuk(jenis: Jenis) -> Dasar {
    let (teks, sumber, tautan) = match jenis {
        Jenis::BandingMenang => (
            "Ongkir retur dikenakan ke penjual bila penyebabnya kelalaian penjual.",
            "FAQ Pengembalian Barang dan Dana, Pusat Edukasi Penjual Shopee",
            Some(FAQ_RETUR),
        ),
        Jenis::PesananGagal => (
            "Biaya hanya dipotong dari pesanan yang berhasil.",
            "FAQ Pengembalian Barang dan Dana, Pusat Edukasi Penjual Shopee",
            Some(FAQ_RETUR),
        ),
        Jenis::KlaimBelumCair => (
            "Klaim sudah disetujui lewat pesan dari platform.",
            "Pesan persetujuan dari platform",
            None,
        ),
        Jenis::PphAgustus => (
            "Shopee memungut PPh 22 pada 1–5 Agustus 2026, lalu berjanji mengembalikannya sampai 30 September 2026.",
            "Pernyataan Shopee yang dikutip DDTCNews, 9 Agustus 2026",
            Some(
                "https://news.ddtc.co.id/berita/nasional/1821497/pph-22-telanjur-dipungut-shopee-akan-kembalikan-mulai-14-agustus",
            ),
        ),
        Jenis::SelisihOngkir => (
            "Selisih ongkir diklaim ke Customer Service dengan nomor resi, paling lambat 30 hari kalender sejak pesanan dibuat.",
            "FAQ ongkir, Pusat Edukasi Penjual Shopee",
            Some("https://seller.shopee.co.id/edu/article/9796"),
        ),
    };
    Dasar {
        teks,
        sumber,
        tautan,
        dicek: DICEK,
    }
}
