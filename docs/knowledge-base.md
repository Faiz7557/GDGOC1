# Knowledge base: Tech League 2026, Software Development

Disusun 26 Desember 2026. Isi: aturan main, pola juara, peta masalah berdata, dan usulan niche. Bagian 4 (penagih hak penjual) adalah usulan utama ronde 4. Bagian 5 dan 6 adalah cadangannya. Semuanya belum final sampai tim menyetujuinya.

**Label bukti**

| Label | Arti |
|---|---|
| `[V]` | Dibaca langsung di sumber aslinya |
| `[M]` | Dari media atau situs vendor |
| `[H]` | Hasil hitungan sendiri, rumusnya ditulis |
| `[N]` | Penilaian kami, bukan fakta |
| `[X]` | Lemah atau belum terbukti. Jangan masuk proposal tanpa cek ulang |

---

## 1. Aturan main

Sumber: `software-development.pdf` `[V]`.

### Tanggal

| Tanggal | Kejadian |
|---|---|
| 4 Jan 2027 | Registrasi ditutup, susunan tim terkunci |
| **6 Jan 2027, 23.59 WIB** | Semua karya masuk. Kode, arsitektur, dan fitur dibekukan |
| 11 Jan | Pengumuman 5 finalis. Konfirmasi hadir di hari yang sama |
| 11–19 Jan | Voting Juara Favorit |
| 12 Jan | Technical meeting |
| 16 Jan, 23.59 WIB | Pitch deck masuk |
| 17 Jan | Final di Zoom: 10 menit presentasi dan demo, 10 menit tanya jawab |
| 30 Jan | Awarding luring. Pemenang yang tidak mengirim wakil kehilangan hadiah |

Sisa waktu dari hari ini: 11 hari `[H]`.

### Rubrik

| Penyisihan | Bobot | Final | Bobot |
|---|---|---|---|
| Agen AI dan kolaborasi manusia | 25% | Demo live dan eksekusi agen | 30% |
| Fungsionalitas dan kualitas teknis | 20% | Penguasaan teknis dan tanya jawab | 25% |
| Identifikasi masalah dan nilai solusi | 20% | Fungsionalitas dan stabilitas | 20% |
| Arsitektur dan rekayasa | 15% | Presentasi dan pitch deck | 15% |
| UI/UX dan poster | 10% | UI/UX dan kesiapan pengguna | 10% |
| Dampak dan keberlanjutan | 10% | | |

60% nilai penyisihan jatuh ke produk yang benar-benar jalan (25 + 20 + 15). Juri menguji sendiri lewat tautan *deployment*, jadi aplikasi harus tahan dipakai tanpa kita di sampingnya.

Rubrik masalah meminta "ketepatan target **satu** pelanggan utama". Dua persona berarti kehilangan poin.

### Empat syarat agen

1. Lebih dari tanya jawab teks.
2. *Tool calling*: memanggil API, basis data, berkas, atau *webhook*.
3. Memecah instruksi tingkat tinggi menjadi sub-tugas, lalu menjalankannya secara berurutan atau adaptif.
4. *Approval gate* sebelum aksi kritis dijalankan permanen.

### Berkas penyisihan

| Berkas | Ketentuan yang mudah terlewat |
|---|---|
| Proposal | Maks. 10 halaman isi. Daftar pustaka maks. 1 halaman, gaya IEEE. Lampiran maks. 5 halaman dengan 3–6 tangkapan layar. PDF maks. 10 MB |
| Format proposal | Times New Roman 12 (judul 14), spasi 1,5, margin kiri 4 cm dan sisi lain 3 cm. Istilah asing dimiringkan. Kode hanya di lampiran, maks. 10 baris per blok |
| Repositori | Publik. README wajib memuat 9 bagian: *header*, fitur, *tech stack*, prasyarat, variabel lingkungan, cara mulai, contoh pakai, akun demo, lisensi |
| Aplikasi | Aktif minimal sampai 19 Jan. Tanpa login, atau disertai akun demo |
| Video | 90 detik sampai 3 menit, minimal 720p, satu *take* tanpa potongan. Durasi di luar rentang: minus 5 poin |
| Urutan video | Alur inti, lalu eksekusi agen yang terlihat, lalu kendali manusia sebelum aksi kritis |
| Poster | 1080 × 1350 px, maks. 5 MB. Kode QR harus terbuka tanpa login sampai 19 Jan |
| Surat orisinalitas | Meterai Rp10.000, maks. 2 MB |
| Nama berkas | `SoftDev_Nama Tim_Nama Ketua Tim_Proposal` (atau `_Poster`, `_Orisinalitas`, `_PitchDeck`) |

### Risiko diskualifikasi

- **Pemakaian AI tanpa deklarasi.** Guidebook mengizinkan AI "sebatas alat bantu" untuk *brainstorming*, dokumentasi, *debugging*, dan *refactoring*. Menulis logika inti tidak ada di daftar itu. Menurut tim, panitia menjawab tidak ada batas. Simpan jawaban tertulisnya, dan tetap deklarasikan.
- **Mengadaptasi kode atau proposal tim lain.** Dari repo referensi kita hanya mengambil pola, bukan kode atau teksnya.
- **Memakai karya yang pernah menang**, termasuk versi pengembangan ulangnya.
- **Data pribadi asli** tanpa persetujuan tertulis. Demo memakai data sintetis.

Di final, 25% nilai menguji penguasaan teknis, termasuk kepemilikan kode. Tiap anggota harus bisa menjelaskan bagian yang dia pegang.

---

## 2. Pola juara

Sumber: [Repository-Lomba](https://github.com/patrick12354/Repository-Lomba), 11 lomba, 5 juara 1 dan 6 juara 2 `[V]`. Yang dibaca adalah dokumen utamanya, bukan seluruh berkas, dan kodenya tidak ditelusuri. Semua entri berasal dari lingkaran tim yang sama dan tidak ada data tim yang kalah. Jadi pola di bawah adalah praktik yang menyertai kemenangan, bukan bukti sebab-akibat.

### Yang paling relevan

| Proyek | Hasil | Inti pelajaran |
|---|---|---|
| **Deciqo** (COMPFEST 18) | Juara 1 dari 600 | Ulasan jadi daftar masalah. Draf listing **ditahan** sampai penjual mengisi fakta yang hilang |
| **Sparekit** (CALIBER, final) | Juara 1 dari 120 | Satu cerita utama: kesiapan *shutdown*. Rekomendasi mengalir jadi tugas dengan setuju atau tolak |
| **PlantPulse** (CALIBER, penyisihan) | Lolos ke final | Memutar ulang 5 kasus lama: alarm muncul 35–42 hari sebelum mesin mati |
| **Nyambung** (IFest) | Juara 2 dari 90 | Celahnya "di antara fitur": menyambungkan anak, keluarga, dan terapis |
| **SINAPS** (ICC) | Juara 2 dari 100 | Jawaban dinilai terhadap kunci ahli, bukan oleh LLM |
| **Neurogaze** (RISTEK) | Juara 2 dari 250 | Sistem menolak membaca data di luar jangkauannya, dan menyebut alasannya |

Enam entri lain (NSC, SPARC, Intelecta, Gelar Rasa, ICONIC, Srifoton) adalah lomba pemodelan data. Yang terpakai dari sana: disiplin *baseline* dan pemetaan rubrik di NSC.

### Sepuluh pola

1. **Satu hero, satu kalimat.** Rencana awal Sparekit dinilai terlalu besar oleh simulasi juri mereka sendiri. Mereka memangkasnya jadi satu hero; modul lain turun menjadi bukti pendukung.
2. **Masalah sempit dengan pemicu jelas.** Naskah Deciqo melarang pembuka "UMKM adalah tulang punggung ekonomi".
3. **AI yang berani menahan.** Momen terkuat Deciqo adalah menolak menulis ukuran yang tidak ada di listing.
4. **Angka dari kode, bukan dari LLM.** LLM hanya membaca, menulis, dan mengelompokkan.
5. **Selalu ada pembanding.** Pada 40 kasus uji sintetis, *chatbot* umum menambah spesifikasi tanpa dasar di 68% draf. Dengan *prompt* hati-hati 15%. Deciqo 0 dari 20 draf yang ditulisnya.
6. **Lingkaran tertutup.** Setelah tindakan dicatat, keluhan baru membuka kembali masalahnya.
7. **Penolakan manusia punya arti.** Sparekit meminta alasan tolak. Nyambung membolehkan tolak tanpa alasan.
8. **Tetap jalan saat AI mati.** Deciqo turun ke mesin aturan dan memberi label jujur di layar.
9. **Demo direkayasa sampai detik.** Ada naskah per detik, tombol *reset*, toko sintetis dengan API sungguhan, dan rencana cadangan.
10. **Batas ditulis sendiri.** Mereka punya daftar klaim yang boleh, yang dilarang, dan ide yang gugur beserta angkanya.

### Yang mereka hindari

*Chatbot* "tanya data", dasbor tanpa tindakan, banyak fitur setara, dan klaim akurasi tanpa pembanding.

### Terjemahan ke rubrik kita

| Rubrik | Pola | Wujud |
|---|---|---|
| Agen 25% | 3, 6, 7 | Jejak langkah agen terlihat, gerbang persetujuan berisi bukti |
| Fungsionalitas 20% | 8, 9 | Mode cadangan tanpa LLM, tombol *reset* demo |
| Masalah 20% | 1, 2 | Satu persona, satu pemicu, satu angka utama |
| Arsitektur 15% | 4 | LLM dan mesin aturan dipisah tegas |
| Dampak 10% | 5, 10 | Tabel uji terhadap *baseline* dan daftar batasan |

---

## 3. Peta masalah

Skor 1–5 dikalikan bobot rubrik penyisihan `[N]`. Ronde 2 menambah syarat: tim tidak punya akses ke penjual, jadi masalah harus bisa dibuktikan dari data terbuka. Karena itu nilai Masalah pada medan A turun dari 5 ke 3 (total 89 menjadi 81). Ronde 3 memastikan narasumber memang tidak ada, jadi nilai Masalah pada medan G turun dari 5 ke 4 (total 94 menjadi 90). Selisih 2 poin di puncak tabel terlalu kecil untuk memutuskan sendirian.

Ronde 4 membaca ulang bunyi rubrik `[V]`: butir Masalah menilai "ketajaman analisis masalah **di sektor ekonomi digital**, ketepatan target satu pelanggan utama, serta orisinalitas dan keunggulan solusi dibanding sistem eksisting". Akibatnya:

- Medan A digeser dari "membela saat retur" menjadi "menagih uang yang salah dipotong" (A+). Nilai Masalah kembali ke 5 karena surat penjual yang terbuka menggantikan wawancara.
- Nilai Masalah medan G turun lagi dari 4 ke 3 (total 90 menjadi 86), karena ekspor kopi bukan inti ekonomi digital.

| Medan | Agen 25 | Fungsi 20 | Masalah 20 | Arsitektur 15 | UI 10 | Dampak 10 | Total |
|---|---|---|---|---|---|---|---|
| **A+. Penagih hak penjual marketplace** | 5 | 4 | 5 | 5 | 4 | 5 | **94** |
| J. Janji privasi aplikasi vs kodenya | 5 | 5 | 4 | 5 | 4 | 4 | 92 |
| G. Bukti lahan kopi untuk EUDR | 5 | 4 | 3 | 5 | 5 | 4 | 86 |
| H. Domain peniru merek Indonesia | 4 | 5 | 3 | 5 | 4 | 4 | 83 |
| B. Pelaporan cepat korban penipuan | 4 | 3 | 5 | 4 | 5 | 4 | 82 |
| A. Sengketa penjual marketplace | 5 | 4 | 3 | 4 | 4 | 4 | 81 |
| M. Penyelidik lowongan kerja palsu | 4 | 4 | 4 | 4 | 4 | 3 | 78 |
| L. Pemeriksa sitasi palsu untuk jurnal | 4 | 5 | 3 | 4 | 3 | 3 | 76 |
| K. Pengaman aksi agen AI | 4 | 4 | 3 | 5 | 3 | 3 | 75 |
| N. Tarif nol persen IEU-CEPA untuk eksportir kecil | 4 | 3 | 4 | 4 | 3 | 4 | 74 |
| C. Penagihan piutang B2B | 4 | 4 | 3 | 3 | 3 | 4 | 71 |
| I. Keberatan merek untuk usaha kecil | 4 | 2 | 4 | 4 | 4 | 3 | 70 |
| D. Rekonsiliasi biaya dan pajak penjual | 3 | 4 | 3 | 4 | 3 | 3 | 67 |
| E. UMKM ikut pengadaan pemerintah | 4 | 2 | 3 | 3 | 3 | 4 | 63 |
| F. Sertifikasi halal usaha mikro | 3 | 3 | 3 | 3 | 3 | 4 | 62 |

### A+. Penagih hak penjual

**Masalah.** Setiap pencairan dana marketplace memuat belasan jenis potongan. Sebagian salah, dan penjual kecil jarang punya waktu memeriksanya satu per satu. Yang paling menyakitkan: banding sudah dimenangkan, tapi uangnya tetap terpotong.

**Bukti dari surat terbuka.** Kami membaca 20 surat penjual tahun 2026 di Media Konsumen tentang retur, potongan, dan kompensasi `[V]`.

| Pola | Jumlah |
|---|---|
| Penjual mempersoalkan biaya atau potongan yang dibebankan kepadanya | 11 dari 20 |
| Platform atau kurir sudah menyetujui atau mengakui, tapi uangnya belum beres | 3 dari 20 |
| Tidak ada tanggapan yang jelas | minimal 4 dari 20 |

Batasnya: ini kumpulan keluhan sepihak yang ditemukan lewat pencarian, jadi tidak menggambarkan semua penjual.

Tiga kasus kunci:

- [Banding disetujui 21 Mei 2026, tapi ongkir retur Rp1.953.000 tetap dipotong](https://mediakonsumen.com/2026/06/29/surat-pembaca/shopee-bebankan-ongkir-retur-rp65-juta-ke-penjual-padahal-barang-tidak-cacat) sehingga penghasilan pesanan itu minus Rp1.664.898.
- [Klaim HP hilang disetujui lewat email resmi](https://mediakonsumen.com/2026/08/30/surat-pembaca/paket-hp-rp-4-300-000-dihilangkan-shopee-xpress-saat-retur-dana-ganti-rugi-penjual-ditahan-dan-sengaja-diulur-ulur-oleh-shopee), tapi Rp4.050.250 belum masuk saat surat ditulis.
- [Tim banding memihak penjual](https://mediakonsumen.com/2026/07/23/surat-pembaca/tiket-ditutup-sepihak-kompensasi-seller-tokopedia-tiktok-shop-masih-gantung-4-bulan), tapi kompensasinya menggantung empat bulan.

**Tiga jam yang berjalan**

| Jam | Isi | Bukti |
|---|---|---|
| 30 hari kalender sejak pesanan dibuat | Batas klaim selisih ongkir akibat kesalahan jasa kirim di Shopee | `[V]` [Pusat Edukasi Penjual](https://seller.shopee.co.id/edu/article/9796) |
| 14 hari kerja | Batas platform menanggapi keberatan tertulis atas biaya dan penalti. Bila diam, keberatan dianggap diterima secara administratif | `[V]` Permendag 19/2026 Pasal 14(5)–(7), lihat medan A |
| 24 bulan | Riwayat laporan penghasilan Shopee yang masih bisa dibuka | `[V]` [Pusat Edukasi Penjual](https://seller.shopee.co.id/edu/article/2035) |

**Datanya bisa dibuat mirip asli.** Shopee menjelaskan tiap komponen laporan penghasilan di halaman di atas `[V]`. Nama kolom laporan TikTok Shop dimuat [RekapCepat](https://www.rekapcepat.id/blog/cara-membaca-settlement-report-marketplace) `[M]`. Penjual mengunduh laporannya sendiri, jadi produk ini tidak butuh API marketplace.

**Model bisnisnya sudah terbukti di luar negeri.** GETIDA menagih potongan salah untuk penjual Amazon dan mengambil 25% dari uang yang berhasil kembali `[M]`.

**Kompetitor lokal** `[M]`

| Produk | Membaca laporan | Menandai keanehan per pesanan | Menyusun klaim, menjaga tenggat, menagih |
|---|---|---|---|
| Shopee Margin Auditor | Ya | Tidak disebut | Tidak disebut |
| sales-akrual (sumber terbuka) | Ya | Sebagian | Tidak disebut |
| RekapCepat | Ya | Hanya selisih total | Tidak disebut |
| BigSeller | Tidak dijelaskan | Tidak disebut | Tidak disebut |

[Jubelio](https://jubelio.com/solusi/rekonsiliasi-marketplace-solusi-untuk-cek-dana-cair-retur-refund-dan-biaya-admin/) mencocokkan dana cair dan memantau selisih, tapi halamannya tidak menyebut penyusunan klaim atau tenggat `[M]`. Mekari belum kami periksa rinci. Tulis "belum kami temukan", bukan "belum ada".

### J. Janji privasi aplikasi vs kodenya

**Masalah.** Pengembang kecil memasang SDK iklan, analitik, dan peta, lalu menyalin kebijakan privasi dari templat. Yang dijanjikan ke pengguna akhirnya berbeda dari yang dikerjakan kode. Mulai 16 Januari 2027, aturan pelaksana UU Pelindungan Data Pribadi berlaku dan isi pemberitahuannya diatur rinci.

| Fakta | Angka | Bukti |
|---|---|---|
| PP 33/2026 berlaku | 16 Jan 2027, sehari sebelum final. Pasal 225: enam bulan sejak diundangkan 16 Jul 2026 | `[V]` [teks PP](https://www.datahukum.com/peraturan/PP_33_Tahun_2026.html), salinan pihak ketiga. Tanggalnya `[H]` |
| Isi pemberitahuan wajib | Tujuh hal: legalitas, tujuan, jenis data, masa retensi, rincian informasi, jangka waktu, hak subjek data (Pasal 62) | `[V]` idem |
| Kewajiban lain | Perjanjian dengan prosesor data (Pasal 14), perbaikan data dalam 3×24 jam (Pasal 71), pemberitahuan kebocoran dalam 3×24 jam (Pasal 114) | `[V]` idem |
| Denda administratif | Paling tinggi 2% dari pendapatan tahunan (Pasal 185) | `[V]` idem |
| Aplikasi yang salah mengisi Data Safety di Google Play | 81% dari hampir 5.000 aplikasi | `[V]` [USENIX Security 2024](https://www.usenix.org/system/files/sec24fall-prepub-399-arkalakis.pdf), sampel global |
| Pengembang yang tidak memakai alat teknis untuk mengenali data yang harus diungkap | 60% dari 53 responden | `[V]` [PETS 2025](https://petsymposium.org/popets/2025/popets-2025-0094.pdf), pembuat aplikasi anak |
| Pengembang yang merasa pengaturan SDK sulit | 64% | `[V]` idem |
| Kendala bahasa | Pengembang yang bahasa ibunya bukan Inggris kesulitan memahami aturan Data Safety | `[V]` [Khandelwal dkk.](https://arxiv.org/pdf/2306.08111v1), wawancara |

Google menegaskan bahwa pengembang ikut bertanggung jawab atas data yang diambil SDK pihak ketiga `[M]`, dari [Bantuan Play Console](https://support.google.com/googleplay/android-developer/answer/10787469).

**Uji kami sendiri, 26 Des 2026.** Kami membandingkan pelacak di laporan Exodus dengan Data Safety untuk 30 aplikasi Indonesia yang datanya lengkap, dari 75 nama paket yang dicoba. Daftarnya dipilih manual, jadi tidak mewakili populasi.

- Median 6 pelacak per aplikasi `[V]`.
- Dengan saringan ketat (laporan 2026, ada SDK iklan atau atribusi), hanya 1 dari 17 yang tidak mendeklarasikan ID perangkat `[V]`.
- Saringan longgar memberi 18 dari 30, tapi memakai izin akses sebagai penanda. Izin tidak membuktikan data dikumpulkan, jadi **angka ini tidak boleh dipakai**.
- Kesimpulannya, aplikasi besar relatif rapi.

**Uji di pengembang kecil, 26 Des 2026.** Kami mencari repositori Flutter publik di GitHub yang memuat teks kebijakan privasi berbahasa Indonesia. Dari 165 repositori unik, 120 diperiksa dan 60 punya kebijakan yang cukup utuh `[V]`.

| Hasil | Angka |
|---|---|
| Memasang paket lokasi, notifikasi, analitik, atau peta | 26 dari 60 |
| Minimal satu paket itu tidak disebut di kebijakannya | **18 dari 26 (69%)** |
| Memasang paket lokasi tapi kebijakannya tidak menyebut "lokasi" | **12 dari 17** |
| Dari 7 kasus lokasi yang dicek, kodenya memanggil pengambilan lokasi | 5 dari 7 |

Batasnya: pencocokan memakai kata kunci, paling banyak 3 berkas per repositori dibaca, dan banyak yang mungkin tugas kuliah atau belum dirilis. Lokasi yang hanya dipakai di perangkat juga belum tentu dihitung "dikumpulkan". Sebut ini uji awal, bukan statistik nasional.

**Uji di aplikasi sendiri: Nyambung (IFest 2026)** `[V]`. Aplikasi Flutter ini mengolah suara, foto, dan data anak. Kami menelusuri janjinya ke kode:

| Janji di layar | Yang dilakukan kode | Hasil |
|---|---|---|
| Rekaman suara tidak disimpan server | Diteruskan ke ElevenLabs, hanya ID suara yang disimpan | Ditepati |
| Foto dikirim hanya setelah disetujui | Dialog persetujuan muncul sebelum pengiriman | Ditepati |
| Daftar yang dibagikan sebelum menghubungkan terapis: ketukan, waktu, rutinitas | Nama panggilan dan usia anak ikut dikirim dan disimpan | **Selisih** |
| "Batas produk" menyebut AI Google saja | Server bisa memakai OpenAI. Dialog foto sudah menyebut keduanya | **Selisih** |
| "Hapus semua data" | Hanya menghapus di perangkat. Tiruan suara di server tidak ikut dihapus, dan token untuk mencabutnya hilang | **Perlu dijelaskan ke pengguna** |

Tidak satu pun dari tiga selisih itu tertangkap oleh pencocokan daftar SDK. Jadi keunggulan ide ini ada di pembacaan janji, bukan di pemindaian paket. Nyambung pernah menang, sehingga hanya boleh menjadi bahan uji, bukan bagian karya. Aplikasi Flutter lain yang tersedia: mobile CALIBER dan Makhraj (MTQMN, memakai kamera dan mikrofon).

**Kompetitor**

| Produk | Yang dikerjakan | Yang tidak disebut di halamannya |
|---|---|---|
| Google Checks | Pemeriksaan privasi aplikasi dan kode. Dilaporkan tutup akhir September 2026 `[M]`. Alamatnya kini dialihkan ke google.com `[V]`, tapi kami tidak menemukan pengumuman resmi Google | |
| Privado | Pemindaian kode dan aplikasi, mulai US$800 per aplikasi per bulan `[M]`. Versi sumber terbukanya mendukung Java dan Python | UU PDP |
| play-data-safety-skill | Mengisi CSV Data Safety dari kode Android `[M]` | Flutter, pembandingan dengan kebijakan privasi, PR perbaikan |
| rn-privacy | Hal serupa untuk React Native `[M]` | Flutter, pembandingan dengan kebijakan privasi |
| PolicyGapper | Riset: membandingkan kebijakan dengan Data Safety, presisi 0,75 dan *recall* 0,77 `[M]` | Tidak membaca kode, tidak memperbaiki |

Belum kami temukan yang menyatukan kode, kebijakan privasi, Data Safety, dan PP 33/2026, lalu membuka perbaikannya. Pengisi CSV saja sudah ada, jadi itu bukan pembeda.

### K–N, ringkas

- **K. Pengaman aksi agen AI.** Paling cocok dengan tema, dan survei 2026 menunjukkan insiden agen sering terjadi `[M]`. Tapi sudah ada beberapa proyek Rust sumber terbuka (Arbitus, MCPDome, keepgate), dan pelanggannya di Indonesia belum jelas.
- **L. Sitasi palsu.** 1 dari 277 makalah PubMed awal 2026 memuat referensi rekaan `[M]`. Datanya terbuka penuh, tapi alat gratisnya sudah banyak dan kaitan ke ekonomi digital lemah.
- **M. Lowongan palsu.** Penggunanya mudah ditemui di kampus. IASC mencatat 23.906 laporan penipuan kerja sampai 30 April 2026 `[M]`. Kelemahannya: banyak kasus terjadi di WhatsApp, dan tidak ada sumber resmi tunggal untuk memastikan lowongan itu asli.
- **N. IEU-CEPA.** Ditargetkan berlaku 1 Januari 2027 `[M]`. Aturan asal barangnya rumit, dan kami tidak menemukan data pemanfaatannya.

### G. Bukti lahan kopi untuk EUDR

**Masalah.** Mulai 30 Desember 2026, importir besar dan menengah di Uni Eropa wajib membuktikan kopinya tidak berasal dari lahan yang digunduli setelah 31 Desember 2020. Mereka meminta koordinat tiap kebun ke eksportir Indonesia. Kebun kopi rakyat yang teduh sering terbaca sebagai hutan di peta, sehingga petani yang patuh bisa ikut tersisih.

| Fakta | Angka | Bukti |
|---|---|---|
| Mulai berlaku | 30 Des 2026 untuk operator besar dan menengah, 30 Jun 2027 untuk mikro dan kecil. Halaman resmi diperbarui 21 Des 2026, tidak ada penundaan baru | `[V]` [Komisi Eropa](https://green-forum.ec.europa.eu/nature-and-biodiversity/deforestation-regulation-implementation_en) |
| Kelas risiko negara | Indonesia standar, Vietnam rendah. Uji tuntas yang disederhanakan hanya untuk negara risiko rendah | `[V]` [daftar negara](https://green-forum.ec.europa.eu/nature-and-biodiversity/deforestation-regulation-implementation/countries-and-partnerships/country-classification-list_en) |
| Ekspor kopi ke UE, 2025 | US$752 juta | `[M]` mengutip Kemendag |
| Area kopi yang bebas deforestasi | 87,9% dari area kopi terpetakan 2024 | `[V]` [Satriawan dkk. 2026](https://doi.org/10.1088/1748-9326/aeb1e2) |
| Area yang rawan salah tuduh ("berpotensi bebas deforestasi") | 3,5–8,6% | `[V]` idem |
| Kebun campur non-karet yang salah terpetakan sebagai hutan | 59%. Seluruh kebun campur 63% | `[V]` [van Noordwijk dkk. 2025](https://doi.org/10.1002/pan3.70088). Tanpa selang kepercayaan, memakai peta UE versi lama |
| Petani kopi yang masuk proses STDB | 30.917 dari 1,85 juta, ±1,7% | `[V]` Satriawan dkk., persentase `[H]` |
| Biaya tambahan kepatuhan | Rp500–700 per kg | `[M]` perkiraan satu pengurus AEKI, [Kontan 19 Nov 2026](https://industri.kontan.co.id/news/eudr-tambah-biaya-ekspor-kopi-ri-hingga-rp-700-per-kg-eksportir-kecil-tertekan) |
| Petani per kontainer | ±33 petani untuk 19 ton (0,69 ha per petani × 836 kg per ha) | `[H]` rata-rata kasar |

**Suara pengguna yang sudah tercetak.** Dalam artikel Kontan itu, pengurus AEKI menyebut eksportir kecil kekurangan tenaga untuk mengurus berkas. Ia juga memberi contoh lahan yang bukan hutan lindung menurut datanya, tapi hutan lindung menurut data UE `[M]`. Ia menambahkan bahwa pembelian dari petani tanpa koordinat belum terdampak langsung.

**Dasar aturannya.** [Panduan resmi 2026](https://green-forum.ec.europa.eu/document/download/030c9bf7-a935-4d4d-91c6-bbddd745c181_en) menyatakan lahan yang dominan dipakai sebagai agroforestri dihitung sebagai pemakaian pertanian, bukan hutan `[V]`. Batasnya: kopi yang hanya hasil sampingan skala kecil di dalam hutan tetap dihitung hutan `[V]`.

**Data yang sudah diuji 26 Des 2026**

| Data | Hasil uji |
|---|---|
| [Hansen Global Forest Change 2025](https://storage.googleapis.com/earthenginepartners-hansen/GFC-2025-v1.13/), 30 m | Terbaca per potongan tanpa akun, 4–9 detik per lokasi untuk dua lapis. Kotak uji di Gayo: 654 dari 25.600 piksel kehilangan tutupan pohon pada 2021–2025 `[V]` |
| [Peta kopi Indonesia 2016, 2020, 2024](https://doi.org/10.5281/zenodo.20509111), 30 m, CC BY 4.0 | Tersedia, 357,5 MB. Isinya belum diunduh `[V]` |
| Peta hutan 2020 milik UE (GFC2020) | **Server JRC sedang tidak tersedia.** Alternatifnya Google Earth Engine, dan tim sudah punya akunnya `[V]` |
| [Aturan berkas GeoJSON UE](https://eudr.webcloud.ec.europa.eu/tracesnt/help/eudr-documentation/operator/geojson-description.html), 17 Agu 2026 | Terbaca lengkap, memuat 16 jenis galat yang bisa langsung dijadikan kasus uji `[V]` |

**Kompetitor** `[M]`, dari halaman masing-masing: KoltiTrace, PasarMIKRO, TREEO, dan TraceX mengurus pendataan petani dan ketertelusuran. Koltiva sudah menandai tumpang tindih dan tuduhan deforestasi palsu. FarmRoots, juara 1 Hack-AI-thon 2026 di Italia menurut README-nya, mendeteksi hutan dari satelit. Belum kami temukan yang menyusun berkas pembelaan per kebun lalu menghitung ulang isi kontainer. Jadi jangan menjual "deteksi deforestasi", karena itu sudah ramai.

### H. Domain peniru merek Indonesia

- Setiap sertifikat situs baru tercatat di log publik. Uji kami membaca 588.800 sertifikat (698.275 nama domain, 44,6 menit penerbitan) dari satu log dalam 41 detik `[V]`.
- Muncul nama yang mirip layanan MyPertamina, DANA, dan BPJS. Situsnya tidak kami buka, jadi belum terbukti jahat. Banyak hasil lain salah tangkap, misalnya nama terowongan VPN yang memuat nama GoPay.
- Median umur situs *phishing* 5,46 jam ([studi WWW 2025](https://par.nsf.gov/servlets/purl/10617182)) `[M]`, dari ringkasan pencarian. Agen yang menunggu persetujuan manusia berisiko terlambat.
- **Kelemahan:** pelanggan utamanya kabur. Kasus pencatutan nama BPR yang kami temukan terjadi lewat WhatsApp dan Facebook, bukan domain.

### I. Keberatan merek untuk usaha kecil

- Permohonan merek diumumkan dua bulan, dan keberatan hanya bisa diajukan pada masa itu. Biayanya Rp1,5 juta per permohonan `[M]`.
- **Kelemahan:** situs DJKI menolak pengambilan otomatis lewat proteksi bot, dan pemantauan merek sudah dijual Mebiso serta Brandmark `[M]`.

Medan yang gugur lebih awal: penolakan ekspor pangan di AS (kasus Indonesia 2026 sedikit dan terpusat di udang), Coretax (data tertutup), dapur MBG (data tertutup).

### A. Sengketa penjual marketplace

**Masalah.** Saat pembeli mengajukan retur, penjual harus membuktikan dirinya benar dalam hitungan hari. Kalau ia diam sampai tenggat, permintaan bisa disetujui otomatis.

**Jam yang merugikan penjual**

| Aturan | Isi | Bukti |
|---|---|---|
| TikTok Shop by Tokopedia | Tinjau permintaan dalam 2 hari kalender. Lewat dari itu disetujui otomatis | `[V]` [kebijakan, 10 Des 2026](https://seller-id.tokopedia.com/university/essay?knowledge_id=1683292773779217&default_language=id-ID) |
| Sama | Barang retur yang diatur pembeli: tinjau dalam 2 hari kerja, lalu disetujui otomatis | `[V]` idem |
| Sama | Bukti tambahan saat banding diminta masuk dalam 24 jam | `[V]` idem |
| Sama | Penjual yang tidak meninjau >90% permintaan tepat waktu selama sebulan dikenai persetujuan otomatis minimal 15 hari | `[V]` idem |
| Shopee | Banding dalam 3 hari kerja setelah keputusan | `[V]` [edukasi penjual](https://seller.shopee.co.id/edu/article/24020) |
| Shopee | Bukti wajib berbeda untuk tiap alasan banding | `[V]` [tabel bukti](https://seller.shopee.co.id/edu/article/17226) |

Pusat Bantuan Shopee menyebut 2 hari kerja untuk barang retur yang salah atau rusak `[M]`. Tenggat harus dibaca dari data kasus, bukan ditanam di kode.

**Jam yang bekerja untuk penjual**

Permendag 19/2026, berlaku sejak 8 Juni 2026, Pasal 14 ([teks](https://perpajakan.ddtc.co.id/id/sumber-hukum/peraturan-pusat/peraturan-menteri-perdagangan-19-tahun-2026)) `[V]`:

- Ayat (5): pedagang berhak mengajukan keberatan tertulis atas perubahan sepihak, biaya, penalti, dan hal lain yang tidak disepakati sebelumnya.
- Ayat (6): platform wajib menanggapi paling lambat 14 hari kerja.
- Ayat (7): bila tidak ditanggapi, keberatan "dianggap diterima secara administratif" dan bisa menjadi dasar penyelesaian sengketa.

Batasnya: ayat (7) **tidak** berarti uang otomatis kembali, dan pasal ini tidak menyebut keputusan retur. Pakai jalur ini untuk biaya dan penalti. Kemendag juga menyatakan terbuka merevisi aturan ini pada 10 Des 2026 `[M]`.

**Data pendukung**

| Fakta | Angka | Bukti |
|---|---|---|
| Usaha e-commerce 2024 | 4,40 juta, naik 15,3% | `[M]` mengutip BPS |
| Yang berjualan lewat marketplace | 17,23% | `[M]` mengutip BPS |
| Perkiraan penjual marketplace | ±758 ribu usaha (4,40 juta × 17,23%) | `[H]` |
| Total potongan menurut penjual | 25–30% dari harga jual | `[M]` klaim individu |
| Kontribusi penjual untuk ongkir retur TikTok Shop | Sampai Rp5.000 per pengiriman, Rp10.000 per transaksi | `[M]` ada sumber yang bertentangan |
| Dana 217 penjual yang ditahan | ±Rp24 miliar, Rp16,7 miliar terkait *fraud* | `[M]` pernyataan platform |
| Kerugian per retur tidak sesuai | "Minimal 150% nilai transaksi" | `[X]` studi hukum normatif, tanpa ukuran sampel |

**Kasus nyata** (surat pembaca, versi penjual) `[M]`:

- [Penjual kalah Rp703.805](https://mediakonsumen.com/2026/05/12/surat-pembaca/tiktok-tokopedia-abaikan-bukti-kuat-penjual-dan-mengembalikan-dana-ke-pembeli-meski-retur-tidak-sesuai). Ia punya video QC, video *packing*, dan foto kurir. Yang kurang hanya bukti penempelan resi.
- [Retur berisi kotak kosong](https://mediakonsumen.com/2026/07/07/surat-pembaca/shopee-menolak-banding-penjual-atas-barang-retur-kosong-tanpa-ada-pertanggungjawaban-secara-adil). Banding ditolak dengan alasan "bukti sudah sesuai".

Kasus pertama adalah inti produknya: penjual punya banyak bukti, tapi satu bukti yang diminta tidak ada. Ia perlu tahu itu sejak awal. Kasus kedua adalah batasnya: bukti lengkap pun bisa tetap kalah.

**Kompetitor** `[M]`, dari halaman produk masing-masing:

| Produk | Rekam bukti | Pantau tenggat | Cocokkan bukti ke alasan | Susun banding | Keberatan Pasal 14 |
|---|---|---|---|---|---|
| PackProof (Rp412 rb/bulan) | Ya | Tidak disebut | Tidak disebut | Tidak disebut | Tidak disebut |
| PACCO (Rp99–299 rb/bulan) | Ya | Tidak disebut | Tidak disebut | Tidak disebut | Tidak disebut |
| Catatpack (Rp149–299 rb/bulan) | Ya | Tidak | Tidak | Tidak | Tidak disebut |
| PaketSeller (Rp100–250/resi) | Ya | Sebagian | Tidak disebut | Menu ada, tanpa penjelasan | Tidak disebut |

Keempatnya kuat di perekaman bukti. Belum kami temukan yang mengerjakan kasusnya dari awal sampai siap kirim. Pencarian ini terbatas, jadi tulis "belum kami temukan", bukan "belum ada".

**Lubang data**

- Tidak kami temukan statistik resmi tingkat retur, retur curang, atau tingkat menang banding. idEA menyatakan tidak punya data terkonsolidasi soal kasus individual.
- Belum ada data waktu yang dihabiskan penjual per kasus.
- Tutup dengan wawancara 5 penjual: jumlah retur sebulan, menit per kasus, kasus yang lewat tenggat.

### B. Pelaporan cepat korban penipuan

| Fakta | Angka | Bukti |
|---|---|---|
| Laporan ke IASC, 22 Nov 2024–30 Nov 2026 | 780.706 | `[M]` [Liputan6](https://www.liputan6.com/bisnis/read/8356107/ojk-blokir-dana-korban-scam-rp-950-miliar) |
| Korban yang melapor setelah 12 jam | 80% | `[M]` [Kontan](https://keuangan.kontan.co.id/news/iasc-terima-741545-laporan-scam-80-korban-lapor-setelah-12-jam), mengutip Satgas PASTI |
| Potensi kerugian | Rp15,1 triliun | `[M]` mengutip OJK |
| Dana diblokir | Rp950,98 miliar | `[M]` |
| Dana kembali | Rp210,89 miliar, ±1,4% dari potensi kerugian | `[M]`, persentase `[H]` |

Datanya paling kuat dan ceritanya paling menyentuh. Kelemahannya:

- Aksi akhirnya sulit ditunjukkan. Kami tidak menemukan API publik IASC, jadi agen berhenti di "siapkan berkas".
- Pemakaiannya jarang berulang, sehingga cerita keberlanjutannya lemah `[N]`.
- Butuh KTP dan data rekening.
- OJK sedang mengembangkan aplikasi anti-*scam* sendiri `[M]`.

### C–F, ringkas

- **C. Piutang B2B.** 9 dari 10 perusahaan mengalami telat bayar, sekitar sepertiga piutang lewat tempo ([Atradius 2026](https://atradius.be/nl_BE/dam/jcr:fbbfc41b-274f-455f-a8c9-779e494dd459/payment-practices-barometer-indonesia-2026-en.pdf)) `[V]`. Penyebab utama adalah kas pelanggan (62%), yang tidak selesai dengan pengingat otomatis. Ide ini juga mudah ditebak tim lain `[N]`.
- **D. Rekonsiliasi.** Pungutan PPh 22 marketplace berlaku sejak 1 Oktober 2026 `[M]`, lihat riset ronde 5. Sudah diisi Mekari, BigSeller, dan Plexseller `[M]`.
- **E. Pengadaan.** Tidak ketemu angka realisasi yang layak kutip, dan sulit didemokan tanpa akses sistem pemerintah.
- **F. Halal.** Wajib sejak 18 Okt 2026 untuk makanan dan minuman usaha mikro kecil `[M]`. Kaitannya ke ekonomi digital lemah `[N]`.

---

## 4. Usulan niche: penagih hak penjual

> **Kamu sudah menang banding, tapi uangmu tetap dipotong. Agen ini mencocokkan setiap potongan dengan janji platform, lalu menagih yang salah sebelum tenggatnya lewat.**

**Satu pelanggan:** pemilik toko online kecil yang mengurus keuangannya sendiri.

**Pemicu:** laporan penghasilan mingguan keluar.

**Hero:** satu laporan dan setumpuk pesan masuk. Agen menemukan pesanan yang bandingnya dimenangkan tapi ongkirnya tetap dipotong, lalu menyiapkan keberatannya lengkap dengan bukti.

| Langkah | Agen | Manusia |
|---|---|---|
| 1. Baca | Laporan penghasilan, email keputusan, dan chat CS | Mengunggah |
| 2. Hitung | Kode menghitung ulang potongan per pesanan | |
| 3. Adu | Mencocokkan potongan dengan keputusan dan aturan biaya, menunjuk sumbernya | |
| 4. Tahan | Menolak menagih bila potongannya memang benar atau buktinya kurang | Melengkapi bukti |
| 5. Pilih jalur | Klaim selisih ongkir, banding, atau keberatan Pasal 14 | Memilih bila ragu |
| 6. Kirim | Menyusun surat, tiap angka menunjuk ke baris laporan | **Menyetujui sebelum terkirim** |
| 7. Kawal | Menghitung hari kerja, mengingatkan, lalu memeriksa pencairan berikutnya | Menyetujui eskalasi |

**Kecocokan dengan rubrik** `[N]`

| Butir | Jawaban kita |
|---|---|
| Agen 25% | Tujuh langkah yang jalurnya berubah sesuai isi kasus, dengan gerbang persetujuan sebelum surat keluar |
| Fungsionalitas 20% | Juri mengunggah laporan contoh dan melihat hasil tanpa login. Tetap jalan tanpa LLM untuk langkah 2 |
| Masalah 20% | E-commerce, satu pelanggan, bukti surat nyata, dan celah yang belum diisi alat lokal |
| Arsitektur 15% | Uang dihitung mesin Rust dengan desimal pasti. GPT-6 Luna hanya membaca dan menulis |
| UI dan poster 10% | Satu angka besar: "Rp yang bisa ditagih", dan sisa hari tiap klaim |
| Dampak 10% | Rupiah yang ditemukan dan kembali. Peta jalan: komisi dari uang yang berhasil kembali |

**Hubungannya dengan tema.** Penjual menetapkan tujuan dan menyetujui, agen mengerjakan pemeriksaan yang melelahkan. Ini sesuai dengan pengantar guidebook tentang "terbukanya akses ekonomi bagi pelaku usaha".

**Cakupan yang dikunci.** Shopee dulu, tiga jenis kesalahan: menang tapi tetap dipotong, pesanan batal tapi komisi tetap ditarik, dan klaim disetujui tapi belum cair.

**Cara mengukur.** Buat laporan sintetis dengan kesalahan yang ditanam oleh orang yang tidak menulis mesin aturannya. Bandingkan dengan LLM polos: kesalahan yang tertangkap, salah tuduh, dan selisih rupiah. Uji kelayakan kami (400 pesanan, 40 dari 40 tertangkap) **tidak boleh dikutip**, karena pembuat data dan aturannya sama.

**Klaim terlarang**

- "Uang pasti kembali" atau "keberatan otomatis menang". Pasal 14(7) hanya menyebut diterima secara administratif.
- "Terhubung ke Shopee". Penjual mengunggah berkasnya sendiri.
- "Pertama di Indonesia".
- "11 dari 20 penjual dirugikan". Itu proporsi surat keluhan, bukan penjual.
- 4,4 juta sebagai jumlah penjual marketplace. Perkiraan kita ±758 ribu.

**Risiko terbesar**

1. Belum ada data berapa rupiah yang salah dipotong per toko. Tulis sebagai batasan, dan jadikan ukuran pertama setelah lomba.
2. Tarif platform sering berubah dan berbeda per kategori. Karena itu cakupannya dimulai dari kesalahan yang tidak bergantung pada tarif.
3. Juri bisa bertanya "kenapa tidak pakai Excel?". Jawabannya: Excel tidak membaca email keputusan, tidak memilih jalur, dan tidak menjaga tenggat.
4. Belum ada contoh laporan asli. Strukturnya diambil dari dokumentasi, jadi satu berkas asli yang disamarkan akan sangat membantu.
5. Kemendag terbuka merevisi Permendag 19/2026 `[M]`. Aturan harus berupa data yang mudah diganti.

**Hasil purwarupa, 26 Des 2026** `[V]`. Dua berkas HTML di folder `purwarupa/`, tanpa LLM dan tanpa Rust.

| Uji | Penagih hak penjual | Penjaga janji privasi |
|---|---|---|
| Kasus buatan sendiri | 10 dari 10 sesuai harapan | 7 dari 7 sesuai harapan |
| Bahan nyata | 15 kalimat keputusan dari surat penjual: 10 benar, 5 diserahkan ke manusia, 0 salah | Nyambung, 6 temuan: 3 benar, 2 diserahkan ke manusia, 1 salah label |
| Gerbang persetujuan | Menolak kirim tanpa izin dan kirim dua kali | Menolak mengubah kode tanpa izin |

Kasus buatan sendiri tidak boleh dikutip, karena pembuat kasus dan aturannya sama. Kalimat surat adalah cerita penjual, bukan pesan asli platform.

Pelajarannya: yang gagal di kedua purwarupa adalah pemahaman konteks. "Memenangkan mediasi" tidak dikenali sebagai banding yang disetujui. Janji di dialog foto dikira berlaku untuk seluruh aplikasi. Di situlah GPT-6 Luna punya alasan untuk dipakai.

### Riset ronde 5, 26 Des 2026

**Kesalahan potong massal yang diakui platform.** Shopee memungut PPh Pasal 22 pada 1–5 Agustus 2026, lalu pemerintah menunda aturannya. Shopee menyatakan uangnya dikembalikan otomatis lewat penyesuaian saldo, 14 Agustus sampai 30 September 2026 `[M]`, [DDTCNews mengutip laman Shopee](https://news.ddtc.co.id/berita/nasional/1821497/pph-22-telanjur-dipungut-shopee-akan-kembalikan-mulai-14-agustus). Pemungutan berlaku lagi sejak 1 Oktober 2026 `[M]`, [DDTCNews](https://news.ddtc.co.id/berita/nasional/1824416/sebulan-berlaku-setoran-pph-22-dari-shopee-cs-capai-rp25466-miliar). Ini bukan bukti bahwa ada penjual yang belum menerima pengembaliannya.

**Dasar tiap jenis kesalahan, tanpa tabel tarif**

| Jenis | Dasar dari Shopee | Sumber |
|---|---|---|
| Pesanan tidak berhasil, tapi biaya ditarik | Biaya administrasi, pembayaran, dan layanan hanya dipotong dari pesanan yang berhasil | `[V]` [FAQ retur, 14 Des 2026](https://seller.shopee.co.id/edu/article/17055/faq-pengembalian-barang-dan-dana) |
| Pesanan batal, tapi Gratis Ongkir XTRA ditarik | Tidak dikenakan untuk pesanan yang dibatalkan | `[V]` [Gratis Ongkir XTRA, 1 Des 2026](https://seller.shopee.co.id/edu/article/6922) |
| Banding menang, tapi ongkir retur dipotong | Ongkir retur dikenakan ke penjual bila penyebabnya kelalaian penjual | `[V]` FAQ retur |
| Ongkir retur dari Garansi Bebas Pengembalian atau Pengembalian dalam Perjalanan | Tidak ditanggung penjual | `[V]` FAQ retur |
| Selisih ongkir karena kesalahan jasa kirim | Klaim ke Customer Service dengan nomor resi, maks. 30 hari kalender sejak pesanan dibuat | `[V]` [FAQ ongkir, 19 Nov 2026](https://seller.shopee.co.id/edu/article/9796) |
| PPh 22 yang dipungut 1–5 Agustus 2026 | Dikembalikan paling lambat 30 September 2026 | `[M]` DDTCNews |

**Jebakan salah tuduh.** Kompensasi maksimum sama dengan dana yang dikembalikan ke pembeli dikurangi biaya Shopee `[V]` FAQ retur. Jadi kompensasi yang lebih kecil dari harga barang belum tentu salah. Barang rusak oleh kurir tanpa asuransi diganti maks. 10 kali ongkos kirim `[V]`.

**Bentuk laporan asli sudah diketahui.** Berkas `Income.sudah dilepas.*.xlsx` memuat sheet `Summary`, `Penghasilan` (bisa terpecah jadi `Penghasilan - 1`, `- 2`), `Adjustment`, `Seller Fee`, dan `Shipping Fee Discrepancy`. Baris `Penghasilan` ada yang per pesanan dan ada yang per SKU. Nama kolomnya berubah setelah Juni 2026. Sumbernya kode [meirista-business-dashboard](https://github.com/admmeirista/meirista-business-dashboard) dan [shopee-profit-calc](https://github.com/harykheng/shopee-profit-calc) `[M]`. Keduanya tanpa lisensi, jadi hanya nama kolomnya yang kita pakai, bukan kodenya.

**Permendag 19/2026.** Teks Pasal 14 dicek ulang dan cocok `[V]`, [pasal.id](https://pasal.id/peraturan/permen/permendag-no-19-tahun-2026). "Pedagang" mencakup yang berjualan lewat sarana milik platform (Pasal 1 angka 11). Pasal 10(2) mewajibkan platform punya lebih dari satu kanal pengaduan elektronik dan mengumumkan waktu tanggapnya. Keberatan ayat (5) berlaku untuk biaya "yang tidak disepakati sebelumnya", jadi surat harus menunjuk kesepakatan yang dilanggar. Belum ditemukan revisi resmi. Pernyataan Mendag soal peluang revisi yang kami baca bertanggal 17 September 2026, bukan 10 Desember.

**Pesaing baru.** [Shortpay](https://getshortpay.ai/) mencocokkan laporan per pesanan, menyiapkan klaim, melacak tindak lanjut, dan meminta persetujuan manusia `[M]`. Cakupannya Amazon, Walmart, dan TikTok Shop FBT. Shopee dan Indonesia tidak disebut. Konsepnya sudah ada, jadi pembeda kita adalah Shopee Indonesia, Pasal 14, dan keberanian menolak klaim yang salah.

---

## 5. Cadangan: penjaga janji privasi aplikasi

> **Kebijakan privasimu bilang satu hal, kodemu melakukan hal lain. Agen ini menemukan selisihnya, menunjuk barisnya, dan membuka perbaikannya sebelum pengguna yang menemukannya.**

**Satu pelanggan:** pengembang aplikasi Flutter kecil di Indonesia yang merilis sendiri tanpa tim hukum.

**Pemicu:** rilis baru, atau PP 33/2026 yang berlaku 16 Januari 2027.

**Hero:** satu repositori masuk, agen membuktikan janji mana yang ditepati, mana yang tidak, lalu membuka *pull request* perbaikan setelah disetujui.

| Langkah | Agen | Manusia |
|---|---|---|
| 1. Petakan | Kode mengurai repositori: SDK, izin, dan panggilan jaringan | |
| 2. Baca janji | Mengekstrak pernyataan dari kebijakan privasi dan Data Safety | |
| 3. Adu | Mencocokkan keduanya, tiap selisih menunjuk berkas dan baris | |
| 4. Tahan | Menandai "tidak bisa dipastikan dari kode", misalnya masa retensi | Menjawab pertanyaan spesifik |
| 5. Pilih jalan | Menyarankan: hapus pengambilan data, minta izin dulu, atau ungkapkan | **Memilih per selisih** |
| 6. Perbaiki | Menulis perubahan kode, kebijakan, dan CSV Data Safety | **Menyetujui sebelum PR dibuka** |
| 7. Pindai ulang | Membuktikan selisihnya hilang, dan membuka kasus lagi bila ada *commit* baru | |

**Kenapa bisa menonjol** `[N]`

- Aksinya sungguhan: PR di GitHub dan CSV yang bisa diimpor ke Play Console, tanpa simulator.
- Kita sendiri adalah penggunanya. Tim bisa menguji aplikasi buatannya sendiri, jadi ketiadaan narasumber tidak fatal.
- Juri GDGoC paham masalahnya tanpa penjelasan panjang.
- Ada kunci jawaban: selisih ditanam sengaja di aplikasi contoh, lalu agen dibandingkan dengan LLM polos.

**Kenapa Rust masuk akal.** Pengurai `tree-sitter` punya paket Rust untuk Dart dan diperbarui Oktober 2026 `[V]`. Satu berkas biner bisa dijalankan di laptop pengembang, sehingga kode privat tidak perlu diunggah. Kode juga hanya diurai, tidak pernah dijalankan.

**Pembagian kerja mesin.** Kode menemukan SDK, izin, dan baris. Daftar data per SDK diambil dari dokumen resmi pembuatnya. GPT-6 Luna membaca kebijakan, memilih langkah, dan menulis perbaikan.

**Cakupan yang dikunci.** Flutter saja, sekitar 15 SDK terpopuler, tiga jenis selisih: tidak diungkap, diungkap tapi keliru, dan diambil sebelum ada persetujuan.

**Klaim terlarang**

- "Patuh UU PDP" atau "aman dari denda". Agen menemukan selisih, bukan memberi nasihat hukum.
- "81% aplikasi Indonesia melanggar". Sampelnya global.
- "Google resmi menutup Checks". Buktinya masih dari pihak ketiga.
- Menyebut nama aplikasi Indonesia yang diuji, karena berisiko mencemarkan nama baik.

**Risiko terbesar**

1. Bukti di pengembang kecil baru uji awal (26 repositori). Perbesar sampel dan periksa manual sebelum masuk proposal. Laporkan hasil gabungan saja, tanpa nama repositori.
2. SDK terpasang belum tentu aktif. Tingkat keyakinan harus tampil, dan yang meragukan masuk ke langkah 4.
3. Terlihat seperti alat pengembang, bukan ekonomi digital. Bingkainya: kepercayaan pengguna adalah syarat transaksi digital.
4. Isi repositori bisa memuat instruksi jahat untuk LLM. Perlakukan sebagai data, dan batasi alat agen.
5. PP 33/2026 dibaca dari salinan pihak ketiga. Cocokkan dengan JDIH sebelum masuk proposal.

---

## 6. Cadangan: pembela kebun kopi rakyat

> **Satu kebun yang salah terbaca sebagai hutan bisa menahan satu kontainer kopi. Agen ini membela kebun yang benar, dan berani mengeluarkan kebun yang memang bermasalah.**

**Satu pelanggan:** staf ekspor di eksportir kopi kecil-menengah yang memasok importir Uni Eropa.

**Pemicu:** importir meminta koordinat dan bukti kebun untuk satu kontainer.

**Hero:** daftar ±33 kebun yang berantakan masuk, lalu keluar sebagai kontainer yang siap diperiksa importir.

| Langkah | Agen | Manusia |
|---|---|---|
| 1. Baca | Membaca Excel, foto formulir, dan koordinat dari pengepul | |
| 2. Perbaiki | Menemukan lintang-bujur tertukar, zona UTM salah, kebun ganda, dan poligon rusak | Menyetujui perbaikan yang meragukan |
| 3. Uji | Kode membandingkan tiap kebun dengan peta hutan 2020, kehilangan pohon, dan peta kopi | |
| 4. Pilah | Aman, salah tuduh, perlu bukti, atau bermasalah | |
| 5. Kejar | Menulis permintaan bukti yang spesifik untuk pengepul | **Menyetujui sebelum terkirim** |
| 6. Susun ulang | Menghitung kebun mana yang dikeluarkan agar tonase kontrak tetap terpenuhi | Memilih susunan |
| 7. Paketkan | Membuat GeoJSON sesuai aturan UE dan berkas pembelaan per kebun | **Menyetujui sebelum diserahkan** |

**Kenapa bisa menonjol** `[N]`

- Aturannya berlaku seminggu sebelum tenggat karya dan 18 hari sebelum final.
- Aksinya sungguhan tanpa simulator: berkas GeoJSON bisa diperiksa terhadap aturan resmi.
- Agen punya dua arah keberanian: membela dan menolak.
- Bisa diukur tanpa akses pengguna: rusak data yang diketahui jawabannya, lalu bandingkan dengan LLM polos.

**Pembagian kerja mesin.** GPT-6 Luna membaca berkas kotor, memilih alat, dan menulis. Kode menghitung geometri, tumpang tindih, piksel, dan tonase. LLM tidak boleh menentukan status hutan.

**Teknologi** `[V]`

- [`gpt-6-luna`](https://platform.openai.com/docs/models/gpt-6-luna): US$0,10 per juta token masuk dan US$0,50 per juta token keluar. Menerima gambar, *function calling*, dan *structured outputs*. Tidak tersedia di tingkat gratis. Perkiraan biaya US$0,0055 per kontainer (30 ribu token masuk, 5 ribu keluar) `[H]`.
- Rust: `axum`, `geo`, `geojson`, `proj4rs`, `tiff`, dan `async-openai` semuanya diperbarui pada 2026. Rust belum terpasang di laptop yang diperiksa.
- Alasan memakai Rust harus jujur. Kecepatan bukan alasan, karena uji Python kami sudah cukup cepat. Alasan yang kuat: aturan geometri yang ketat, satu berkas biner untuk *deploy*, dan pemeriksaan lewat WebAssembly di peramban sehingga koordinat petani tidak perlu diunggah dulu.

**Klaim terlarang**

- "Lolos EUDR" atau "bebas deforestasi". Keputusan ada di importir dan otoritas UE.
- "Eksportir Indonesia wajib EUDR". Kewajiban hukum ada di operator yang menempatkan barang di pasar UE.
- "Dua pertiga kebun kopi salah terbaca". Angka 59% berlaku untuk kebun campur non-karet pada peta 2010, bukan khusus kopi.
- "Pertama di dunia" atau "pertama di Indonesia".

**Risiko terbesar**

1. Peta hutan UE belum bisa diambil langsung. Ambil potongan wilayah lewat akun Earth Engine tim, dan simpan bersama aplikasi.
2. Alat bisa dipakai mencuci kopi dari hutan. Karena itu agen wajib menahan kebun tanpa bukti, dan alasannya tercatat.
3. Belum ada pengguna yang diwawancarai. Tulis terus terang, dan sandarkan masalah pada studi serta kutipan AEKI.
4. Piksel 30 m kasar untuk kebun di bawah 1 hektare. Hasilnya harus bertingkat keyakinan, bukan ya atau tidak.
5. Kebun demo harus sintetis dan diberi label, supaya tidak menuduh petani sungguhan.
6. Kaitan ke tema ekonomi digital harus eksplisit: data kebun menjadi syarat masuk pasar.
