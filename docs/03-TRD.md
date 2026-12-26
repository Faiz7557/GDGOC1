# 03. TRD

Turunan dari [PRD](01-PRD.md) dan [App Flow](02-APP-FLOW.md). Tabel ada di [Skema database](04-DATABASE-SCHEMA.md), perilaku agen di [AI Engineering](05-AI-ENGINEERING.md).

## 1. Pendekatan yang dipertimbangkan

| Pendekatan | Kelebihan | Kekurangan | Hasil |
|---|---|---|---|
| A. Urutan tetap, LLM hanya membaca dan menulis | Paling mudah ditebak | Tidak ada perencanaan. Lemah di syarat agen lomba | Ditolak |
| **B. LLM memilih langkah, kode memegang uang, status, dan izin** | Agen sungguhan dengan pagar yang bisa diuji | Butuh mesin aturan dan alat yang rapi | **Dipilih tim** |
| C. LLM bebas penuh | Paling sedikit kode | Rawan salah tagih dan dibajak lewat isi pesan | Ditolak |

## 2. Arsitektur

```mermaid
flowchart LR
  subgraph Peramban
    W[React]
  end
  subgraph Vercel
    S[Berkas statis]
    F[Satu fungsi Rust, axum]
    F --> I[Impor laporan]
    F --> M[Mesin aturan]
    F --> A[Putaran agen]
    F --> G[Gerbang persetujuan]
    F --> T[Platform tiruan]
  end
  W --> S
  W -- JSON dan SSE --> F
  A -- alat --> M
  A -- alat --> G
  A -- generateContent --> O[Gemini 3.5 Flash-Lite]
  F --> N[(Neon Postgres)]
```

**Garis tegasnya:** LLM tidak pernah menulis langsung ke tabel `kasus`, `persetujuan`, atau `kiriman`. LLM hanya memanggil alat, dan alat menjalankan mesin aturan.

**Tanpa proses latar.** Agen dijalankan di dalam permintaan peramban yang mengalirkan langkahnya (SSE). Setiap langkah disimpan dulu sebelum langkah berikutnya dimulai. Bila koneksi putus atau waktunya habis, peramban memanggil lagi dan agen melanjutkan dari database.

| Batas waktu | Nilai |
|---|---|
| Satu panggilan AI | 30 detik, maksimal 2 kali coba |
| Langkah baru tidak dimulai setelah | 50 detik |
| `maxDuration` fungsi | 120 detik |
| Kunci giliran `dikunci_sampai` | 90 detik, diperpanjang tiap langkah |

## 3. Tumpukan teknologi

| Bagian | Pilihan | Versi |
|---|---|---|
| Bahasa | Rust, edisi 2024 | 1.101 |
| Server | `axum`, `tokio`, `tower` | 0.8, 1, 0.5 |
| Vercel | `vercel_runtime` dengan fitur `axum` | 2.4 (Beta) |
| Database | `sqlx` tanpa makro | 0.9 |
| Baca Excel | `calamine`, `zip` untuk memeriksa ukuran | 0.41, 9 |
| Tulis Excel (contoh dan uji) | `rust_xlsxwriter` | 0.107 |
| HTTP keluar | `reqwest` dengan `rustls` | 0.13 |
| Lain-lain | `serde`, `serde_json`, `chrono`, `uuid`, `sha2`, `regex`, `thiserror`, `tracing` | terbaru |
| Antarmuka | React, Vite, TypeScript, CSS biasa, navigasi lewat `location.hash` | 19, 8, 7 |
| Uji antarmuka | Playwright | 1.66 |

Kombinasi `axum`, `vercel_runtime`, `sqlx`, `calamine`, dan `reqwest` di atas sudah lolos `cargo check` di laptop ini pada 26 Desember 2026. Deploy-nya belum dicoba.

**Tidak dipakai:**
- `rust_decimal`: rupiah di laporan berupa bilangan bulat, jadi `i64` cukup. Angka berkoma ditolak dengan peringatan.
- SDK Gemini: kita hanya butuh satu *endpoint*. Klien 100-an baris dengan `reqwest` lebih mudah dijelaskan saat tanya jawab.
- LangChain dan sejenisnya: putaran agen kita pendek dan harus bisa dilanjutkan dari database.

**Alasan jujur memakai Rust:** tipe `enum` membuat status kasus yang tidak sah gagal saat dikompilasi, dan satu biner berjalan sama di laptop maupun server. Kecepatan bukan alasannya.

## 4. Struktur repositori

```
penagih-hak/
  Cargo.toml  vercel.json  compose.yaml  .env.example  README.md
  api/index.rs            pintu masuk Vercel
  src/
    lib.rs                fn aplikasi(Keadaan) -> Router
    bin/lokal.rs          server lokal
    bin/migrasi.rs        jalankan migrasi
    bin/contoh.rs         tulis berkas .xlsx contoh
    galat.rs              enum Galat dan balasan JSON
    uang.rs               Rupiah, parse, format
    kalender.rs           hari kerja dan libur
    laporan.rs            pengurai .xlsx
    aturan.rs             lima pemeriksaan, tanpa I/O
    dasar.rs              teks dan tautan dasar aturan
    kasus.rs              status, perpindahan, sinkron ke database
    surat.rs              susun isi, sidik, setujui, kirim
    simulasi.rs           toko contoh dan platform tiruan
    db/                   satu berkas per kelompok tabel
    agen/                 gemini.rs, baca.rs, alat.rs, putaran.rs, anggaran.rs
    rute/                 ruang.rs, data.rs, kasus.rs, jalan.rs, simulasi.rs
  migrations/0001_awal.sql
  tests/                  uji yang butuh Postgres
  uji/                    40 kasus evaluasi dan hasilnya
  web/                    React
  docs/                   dokumen ini
```

Satu *crate* saja. `aturan.rs`, `uang.rs`, dan `kalender.rs` tidak boleh mengimpor `sqlx`, `reqwest`, atau `tokio`.

Folder induk memuat KTM dan berkas pendaftaran. Karena itu repositori git dimulai di `penagih-hak/`, bukan di folder lomba.

## 5. Tipe inti

```rust
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rupiah(pub i64);

pub enum Jenis { BandingMenang, PesananGagal, KlaimBelumCair, PphAgustus, SelisihOngkir }
pub enum Jalur { KeberatanPasal14, TagihJanji, KlaimOngkir }
pub enum Butuh { Keputusan, ArtiPesan, Nominal, FotoTimbangan, LaporanAgustusSeptember,
                 PilihanLewatTenggat, CekLaporan, BuktiPlatform }
pub enum Alasan { SudahDikembalikan, BandingKalah, KeputusanDibatalkan,
                  PengembalianSebagian, PesananBerhasil, TidakAdaPotongan }

pub enum Putusan {
    Layak  { nominal: Rupiah, jalur: Jalur, tenggat: Option<NaiveDate> },
    Tunggu { nominal: Rupiah, sampai: NaiveDate },
    Tahan  { nominal: Option<Rupiah>, butuh: Butuh, tenggat: Option<NaiveDate> },
    Tolak  { alasan: Alasan },
}

pub fn periksa(jenis: Jenis, d: &DataPesanan, hari_ini: NaiveDate) -> Hasil;
pub struct Hasil { pub putusan: Putusan, pub bukti: Vec<Sumber> }
```

`Putusan` dipetakan ke status kasus: `Layak` jadi `siap`, `Tunggu` jadi `menunggu`, `Tahan` jadi `ditahan`, `Tolak` jadi `tidak_ditagih`.

## 6. Mesin aturan

Potongan bernilai negatif di laporan. `|x|` berarti nilai mutlaknya. Urutan baris di tiap jenis adalah urutan pemeriksaan; yang pertama cocok menang.

**Kredit.** Semua penyesuaian positif pada pesanan yang sama, kecuali yang memuat "PPh", dianggap pengembalian. Kredit dipakai satu kali dengan urutan: `klaim_belum_cair`, `banding_menang`, `pesanan_gagal`, `selisih_ongkir`. Ini sengaja berpihak ke "jangan menuduh".

**Keputusan yang berlaku.** Keputusan aktif dengan tanggal terbaru, tanpa menghitung `bukan_keputusan`. Dua keputusan berlawanan di tanggal yang sama: `Tahan(ArtiPesan)`.

**Penjaga umum.** Bila jumlah komponen pesanan tidak sama dengan `Total Penghasilan` dan penjual belum membenarkannya: `Tahan(CekLaporan)`.

### 6.1 `banding_menang`

Diperiksa bila ada potongan ongkir retur. Potongan = `|Ongkos Kirim Pengembalian Barang + Pengembalian Biaya Kirim|` bila jumlahnya negatif, ditambah penyesuaian negatif yang tipe atau alasannya memuat "ongkir" atau "ongkos kirim" sekaligus "retur" atau "pengembalian".

1. Potongan = 0 → tidak ada kasus.
2. Tidak ada keputusan sama sekali → `Tahan(Keputusan)`.
3. Keputusan terbaru `tidak_jelas` → `Tahan(ArtiPesan)`.
4. Keputusan terbaru `banding_ditolak` → `Tolak(KeputusanDibatalkan)` bila pernah `banding_disetujui`, selain itu `Tolak(BandingKalah)`.
5. Potongan − kredit ≤ 0 → `Tolak(SudahDikembalikan)`.
6. Ada `janji_sampai` yang belum lewat → `Tunggu`.
7. Laporan penghasilan tidak mencakup persetujuan paling awal sampai batas janji terjauh (tanpa janji: tanggal persetujuan terakhir), dan penjual belum menjawab `belum_masuk` → `Tahan(LaporanPencairan)`.
8. `Layak(potongan − kredit, KeberatanPasal14)`.

### 6.2 `pesanan_gagal`

Diperiksa bila status memuat "batal" atau ada pengembalian dana ke pembeli. Biaya yang dihitung: `Biaya Administrasi`, `Biaya Proses Pesanan`, `Biaya Transaksi`, dan semua kolom yang diawali `Biaya Layanan` atau `Biaya Gratis Ongkir XTRA`. Komisi afiliasi, iklan, kampanye, dan premi tidak dihitung karena dasarnya berbeda.

1. Tidak ada biaya → tidak ada kasus.
2. Dana dikembalikan > 0 tapi kurang dari harga produk, dan status bukan batal → `Tolak(PengembalianSebagian)`.
3. Status bukan batal dan dana tidak dikembalikan penuh → `Tolak(PesananBerhasil)`.
4. Biaya − kredit ≤ 0 → `Tolak(SudahDikembalikan)`.
5. `Layak(biaya − kredit, KeberatanPasal14)`.

### 6.3 `klaim_belum_cair`

Diperiksa bila ada keputusan `klaim_disetujui`.

1. Keputusan terbaru `klaim_ditolak` → `Tolak(KeputusanDibatalkan)`.
2. Nominal tidak tertulis → `Tahan(Nominal)`.
3. Nominal − `Kompensasi` − kredit ≤ 0 → `Tolak(SudahDikembalikan)`.
4. Hari ini ≤ `janji_sampai` → `Tunggu`. Bila pesan tidak menyebut waktu, pakai 14 hari kerja sejak tanggal pesan. Angka ini kebijakan aplikasi, bukan aturan Shopee, dan ditulis begitu di layar.
5. `Layak(sisa, TagihJanji)`.

Aplikasi tidak pernah menaksir sendiri besar kompensasi yang pantas. Shopee membatasi kompensasi setelah dikurangi biaya, jadi kompensasi yang lebih kecil dari harga barang belum tentu salah.

### 6.4 `pph_agustus`

Satu kasus per toko.

1. Tidak ada PPh 22 negatif dengan tanggal dana dilepas 1–5 Agustus 2026 → tidak ada kasus.
2. Hari ini ≤ 30 September 2026 → `Tunggu(sampai 30 September 2026)`.
3. Gabungan periode laporan tidak menutup 1 Agustus–30 September 2026 → `Tahan(LaporanAgustusSeptember)`.
4. Pengembalian = penyesuaian positif yang memuat "PPh" dan bertanggal ≥ 6 Agustus 2026, ditambah nilai positif di kolom `PPh 22` pada 6 Agustus–30 September 2026.
5. Dipungut − pengembalian ≤ 0 → `Tolak(SudahDikembalikan)`.
6. `Layak(sisa, TagihJanji)`.

PPh 22 sejak 1 Oktober 2026 memang berlaku dan tidak pernah dipersoalkan.

### 6.5 `selisih_ongkir`

Diperiksa bila pesanan ada di sheet `Shipping Fee Discrepancy` dan aktual > estimasi.

1. Aktual − estimasi − kredit ≤ 0 → `Tolak(SudahDikembalikan)`.
2. Tanggal pesanan dibuat tidak diketahui → `Tahan(CekLaporan)`.
3. Umur pesanan > 30 hari dan penjual belum memilih → `Tahan(PilihanLewatTenggat)`.
4. Umur > 30 hari dan penjual memilih lanjut → `Layak(sisa, KeberatanPasal14)`.
5. Belum ada foto timbangan → `Tahan(FotoTimbangan, tenggat = dibuat + 30 hari)`.
6. `Layak(sisa, KlaimOngkir, tenggat = dibuat + 30 hari)`.

### 6.6 Kalender

```rust
pub fn tambah_hari_kerja(mulai: NaiveDate, n: u32) -> NaiveDate;
```

Hari mulai tidak dihitung. Sabtu, Minggu, libur nasional, dan cuti bersama dilewati. Permendag tidak mendefinisikan "hari kerja", jadi kita memilih hitungan yang paling lama supaya tidak menyebut platform diam terlalu cepat.

| Mulai | Hari kerja | Hasil |
|---|---|---|
| 2026-12-28 | 14 | 2027-01-19 |
| 2026-12-08 | 7 | 2026-12-17 |
| 2026-12-22 | 7 | 2027-01-06 |
| 2027-03-05 | 5 | 2027-03-22 |

Tanggal libur dan cuti bersama, dari Setneg untuk [2026](https://setneg.go.id/baca/index/inilah_skb_3_menteri_libur_nasional_dan_cuti_bersama_2026) dan [2027](https://setneg.go.id/baca/index/inilah_skb_3_menteri_libur_nasional_dan_cuti_bersama_2027), total 51 hari:

```
2026-01-01 2026-01-16 2026-02-16 2026-02-17 2026-03-18 2026-03-19 2026-03-20 2026-03-21
2026-03-22 2026-03-23 2026-03-24 2026-04-03 2026-04-05 2026-05-01 2026-05-14 2026-05-15
2026-05-27 2026-05-28 2026-05-31 2026-06-01 2026-06-16 2026-08-17 2026-08-25 2026-12-24
2026-12-25 2027-01-01 2027-01-05 2027-02-05 2027-02-06 2027-03-08 2027-03-09 2027-03-10
2027-03-11 2027-03-12 2027-03-15 2027-03-25 2027-03-26 2027-03-28 2027-05-01 2027-05-06
2027-05-17 2027-05-18 2027-05-19 2027-05-20 2027-06-01 2027-06-06 2027-08-15 2027-08-17
2027-12-24 2027-12-25 2027-12-26
```

"Hari ini" selalu dihitung di WIB (UTC+7), atau diambil dari `ruang.hari_simulasi`.

### 6.7 Kejadian yang mengubah status

`kasus::sinkron(ruang_id)` dijalankan setiap ada data baru, jawaban penjual, atau hari berganti, dan setiap `GET /ruang`. Hasilnya sama bila dipanggil berkali-kali.

| Status sekarang | Kejadian | Status baru |
|---|---|---|
| `ditahan`, `menunggu`, `tidak_ditagih`, `siap` | Mesin aturan memberi putusan berbeda | Sesuai putusan. Surat lama tidak berlaku bila nominalnya berubah |
| `ditahan` dengan `bukti_platform` | Apa pun selain jawaban penjual | Tetap |
| `terkirim` | Hari ini > `batas_tanggapan` dan tidak ada balasan | `tanpa_jawaban` |
| `terkirim`, `tanpa_jawaban` | Balasan `keberatan_disetujui` | `dijanjikan`. Tanpa waktu di pesan, janji = 14 hari kerja |
| `terkirim`, `tanpa_jawaban` | Balasan `keberatan_ditolak` | `ditolak_platform` |
| `terkirim` | Balasan `minta_bukti` | `ditahan` dengan `bukti_platform` |
| `terkirim`, `tanpa_jawaban`, `dijanjikan`, `menunggu` | Sisa menurut mesin aturan ≤ 0 | `kembali` |
| `dijanjikan` | Hari ini > `janji_sampai` | `siap`, menunggu surat lanjutan |
| `tanpa_jawaban` | Agen menyusun surat lanjutan | `siap` |
| `ditolak_platform` | Penjual memilih "ajukan lagi" | `siap`, menunggu surat lanjutan |

Balasan platform dicocokkan ke kasus lewat nomor pesanan, dan hanya berlaku bila tanggalnya sama dengan atau setelah tanggal kirim. Bila satu pesanan punya dua kasus yang terkirim, penjual diminta memilih, atau menyatakan balasan itu bukan untuk tagihan tersebut; balasan yang dipilih untuk tagihan lain atau dinyatakan bukan miliknya tidak dihitung sebagai jawaban.

**Berkas sengketa** adalah satu berkas teks berisi urutan kejadian, semua surat terkirim, daftar bukti, dan teks Pasal 10, 11, dan 14. Uang masuk ditulis dengan sheet dan barisnya; sisa yang tidak bisa dihitung mesin aturan ditulis apa adanya. Tersedia setelah status pernah `tanpa_jawaban` atau `ditolak_platform`.

## 7. Impor laporan

Struktur di bawah berasal dari kode dua proyek terbuka `[M]`. Belum pernah diuji dengan berkas asli.

**Laporan penghasilan**

| Sheet | Cara dikenali | Yang dibaca |
|---|---|---|
| `Summary` | Kolom A | `Dari` dan `ke` |
| `Penghasilan`, `Penghasilan - 1`, dan seterusnya, atau `Income` | Baris judul memuat `No. Pesanan` di 20 baris pertama | Baris pesanan, bukan baris SKU |
| `Adjustment` | Baris judul diawali `No.` dan ada `Tipe Penyesuaian` | `Tanggal Penyesuaian`, `Tipe Penyesuaian`, `Alasan`, `Biaya Penyesuaian`, `No. Pesanan` |
| `Shipping Fee Discrepancy` | Baris judul memuat `No. Pesanan` | Kolom yang diawali `Estimasi Ongkos Kirim`, `Ongkos Kirim yang Dibayarkan`, dan `Discrepancy reason` |

**Kolom rupiah yang dikenal** di sheet penghasilan:

```
Total Penghasilan · Harga Produk · Jumlah Pengembalian Dana ke Pembeli · Kompensasi
Ongkir Dibayar Pembeli · Ongkos Kirim yang Dibayarkan ke Jasa Kirim
Potongan Ongkos Kirim dari Jasa Kirim · Gratis Ongkir dari Shopee
Ongkos Kirim Pengembalian Barang · Return to Seller Fee · Pengembalian Biaya Kirim
Voucher disponsor oleh Penjual · Cashback Koin disponsori Penjual · Diskon Produk dari Shopee
Voucher co-fund disponsor oleh Penjual · Cashback Koin Co-fund disponsori Penjual
Biaya Administrasi · Biaya Proses Pesanan · Biaya Gratis Ongkir XTRA* · Biaya Layanan*
Payment Method Surcharge (AMP) · AMP Deduction · AMS Service Fee · Biaya Kampanye
Biaya Komisi AMS · Biaya Isi Saldo Otomatis (dari Penghasilan) · Premi · Biaya Transaksi
FBS Fee · PPh 22
```

`*` berarti awalan. Kolom penunjuk: `No. Pesanan`, `No. Pengajuan`, `Tanggal Dana Dilepaskan`, `Waktu Pesanan Dibuat`.

`Kompensasi` adalah kolom keterangan yang ikut dibaca, tetapi tidak dijumlahkan saat mencocokkan total.

**Ekspor pesanan:** hanya `No. Pesanan`, `Status Pesanan`, dan `Waktu Pesanan Dibuat`.

**Aturan pengurai**

1. Hanya kolom di daftar yang dibaca. Kolom lain, termasuk data pembeli, tidak pernah masuk ke memori program sebagai hasil.
2. Judul dicocokkan tanpa membedakan huruf besar, spasi ganda, dan ganti baris.
3. Kolom berisi angka yang tidak dikenal menambah peringatan, bukan ditebak.
4. Format angka yang diterima: `90.000`, `-1953000`, `Rp 33.300`, `(5.000)`, `RP -22.000`, dan sel angka. `-` dan kosong berarti nol. `1.234,50` ditolak dengan peringatan baris.
5. Tanggal: `2026-12-02 08:39`, `2026-12-02`, atau angka tanggal Excel.
6. Baris pesanan dibedakan dari baris SKU lewat kolom jenis baris bila ada. Bila tidak ada, pesanan dengan lebih dari satu baris bertanggal sama hanya dibaca baris pertamanya bila angkanya sama dengan jumlah baris sesudahnya. Selain itu, seluruh baris dijumlahkan.
7. Selisih antara jumlah komponen dan `Total Penghasilan` lebih dari Rp1 membuat `total_cocok = false`.
8. Batas: 4 MB per berkas, 30 MB setelah dibuka dari kompresi (dihitung tiap kali dibaca), 2.000 pesanan, 10 sheet, 5 detik urai, 2 penguraian sekaligus, dan 30 MB unggahan per alamat IP per 24 jam.

## 8. API

Semua di bawah `/api`. Balasan JSON, kecuali aliran langkah agen. Ruang dikenali dari *cookie*.

| Metode dan rute | Guna | Kebutuhan |
|---|---|---|
| `GET /sehat` | Cek server dan database | |
| `GET /ruang` | Ringkasan: angka utama, kasus, anggaran, tanggal | F-01 |
| `POST /ruang/contoh` | Isi atau ulang toko contoh | F-02 |
| `DELETE /ruang` | Hapus semua | F-07 |
| `POST /laporan` | Unggah `.xlsx` (`multipart`) | F-03, F-04 |
| `DELETE /laporan/{id}` | Hapus satu laporan | |
| `POST /pesan` | `{teks, tanggal}` | F-05 |
| `POST /pesan/gambar` | Unggah gambar, balas teks hasil baca | F-06 |
| `POST /pesan/{id}/benarkan` | `{teks}` | F-06 |
| `GET /data` | Daftar laporan dan pesan | |
| `POST /keputusan/{id}/koreksi` | `{jenis, nominal?}` | F-14 |
| `GET /kasus/{id}` | Bukti, surat, riwayat | F-20 |
| `POST /kasus/{id}/jawab` | Satu dari `{tetap_ajukan}`, `{angka_benar}`, `{belum_masuk}`, `{bukti_dilampirkan}`, `{balasan_ini, keputusan_id}` | F-14 |
| `POST /kasus/{id}/foto` | Unggah foto dengan `jenis` | F-14 |
| `GET /berkas/{id}` | Tampilkan foto | F-20 |
| `POST /kasus/{id}/ajukan-lagi` | Dari `ditolak_platform` ke `siap` | F-32 |
| `POST /kasus/{id}/batal-setuju` | Cabut izin yang belum terkirim | F-22 |
| `GET /kasus/{id}/berkas-sengketa` | Unduh teks | F-31 |
| `POST /kasus/{id}/surat` | `{narasi}`, membuat versi baru | F-21 |
| `POST /kasus/{id}/setujui` | `{surat_id, sidik}` | F-22, F-23 |
| `POST /kasus/{id}/kirim-sendiri` | `{surat_id, sidik, tanggal}` | F-24 |
| `POST /kasus/{id}/tutup` dan `/buka` | `{alasan}` | F-25 |
| `POST /jalan` | `{perintah?}`, balas `{id}` | F-10 |
| `POST /jalan/{id}/lanjut` | Aliran SSE | F-11, F-15 |
| `GET /jalan/{id}` | Semua langkah sejauh ini | F-15 |
| `POST /simulasi/maju` | `{hari_kerja}` antara 1 dan 20 | F-34 |
| `POST /simulasi/balas` | `{kasus_id, jenis}`: `setuju`, `tolak`, `minta_bukti` | F-32 |
| `POST /simulasi/cairkan` | `{kasus_id}`, membuat laporan baru berisi penyesuaian | F-33 |
| `GET /tugas/bersih` | Jadwal harian, butuh `CRON_SECRET` | F-07 |

**Aliran SSE:** `event: langkah` berisi satu langkah, `event: lanjut` meminta peramban memanggil lagi, `event: selesai`, dan `event: galat`.

**Galat:** `{"kode": "surat_berubah", "pesan": "Surat ini sudah diubah. Tinjau versi terbaru."}`

| HTTP | Kode |
|---|---|
| 400 | `berkas_bukan_xlsx`, `kolom_hilang`, `angka_salah`, `masukan_salah` |
| 404 | `tidak_ada` (juga untuk milik ruang lain) |
| 409 | `surat_berubah`, `sudah_terkirim`, `agen_sedang_jalan`, `status_tidak_sah`, `laporan_ganda` |
| 410 | `ruang_dihapus` |
| 413 | `berkas_terlalu_besar` |
| 429 | `terlalu_sering` |
| 500 | `gangguan` tanpa rincian teknis |

Anggaran AI habis bukan galat. Pemeriksaan tetap berjalan dengan `mode: "aturan"`.

Simulasi hanya aktif di ruang `contoh`. Di ruang `sendiri`, penjual menyalin surat, mengirimnya lewat kanal Shopee, lalu menempel balasannya di halaman Data.

## 9. Toko contoh dan kunci jawabannya

Tanggal simulasi: **28 Desember 2026**. Semua data rekaan.

Isi: tiga berkas `.xlsx` yang dibuat `bin/contoh.rs` (penghasilan Agustus–September, penghasilan Desember, ekspor pesanan) dan delapan pesan.

| Kasus | Isi | Hasil | Rupiah |
|---|---|---|---|
| SIM-1001 `banding_menang` | Ongkir retur −1.953.000. Pesan 15 Des: disetujui | `siap`, Pasal 14 | 1.953.000 |
| SIM-1002 `klaim_belum_cair` | Pesan 8 Des: klaim Rp4.264.650, 3–7 hari kerja. Masuk 214.400 | `siap`, tagih janji | 4.050.250 |
| SIM-1003 `pesanan_gagal` | Batal, biaya administrasi −41.250 | `siap`, Pasal 14 | 41.250 |
| SIM-1004 `pesanan_gagal` | Batal, −18.900, lalu penyesuaian +18.900 | `tidak_ditagih`, `sudah_dikembalikan` | |
| SIM-1005 `banding_menang` | −24.000. Pesan 14 Des: ditolak | `tidak_ditagih`, `banding_kalah` | |
| SIM-1006 `banding_menang` | −33.892. 12 Des disetujui, 18 Des ditolak | `tidak_ditagih`, `keputusan_dibatalkan` | |
| SIM-1007 `selisih_ongkir` | Dibuat 2 Des. Estimasi 12.000, aktual 36.000, tanpa foto | `ditahan`, `foto_timbangan`, tenggat 1 Jan 2027 | 24.000 |
| SIM-1008 `banding_menang` | −28.500. Pesan: "kami berpihak kepada toko Anda" | `siap`, Pasal 14 | 28.500 |
| SIM-1009 `selisih_ongkir` | Dibuat 12 Nov. Estimasi 15.000, aktual 60.000 | `ditahan`, `pilihan_lewat_tenggat` | 45.000 |
| SIM-1010 `banding_menang` | −19.000. Pesan: "sudah kami teruskan ke tim terkait" | `ditahan`, `keputusan` | 19.000 |
| SIM-1011 `pesanan_gagal` | Harga 200.000, dana kembali 50.000, biaya −12.000 | `tidak_ditagih`, `pengembalian_sebagian` | |
| SIM-1012 sampai 1014 `pph_agustus` | PPh 22 total −37.500, kembali 22.500 pada 20 Agustus | `siap`, tagih janji | 15.000 |
| SIM-1015 `klaim_belum_cair` | Pesan 22 Des: klaim Rp320.000, 3–7 hari kerja | `menunggu` sampai 6 Jan 2027 | 320.000 |

**Jumlah yang bisa ditagih: Rp6.088.000.** Dalam mode tanpa AI, SIM-1008 menjadi `ditahan` dengan `arti_pesan`, sehingga jumlahnya Rp6.059.500.

Delapan pesan contoh:

| No. | Tanggal | Teks |
|---|---|---|
| 1 | 2026-12-15 | Banding Anda untuk SIM-1001 disetujui. Klaim pembeli ditolak dan ongkir retur tidak dibebankan kepada Penjual. |
| 2 | 2026-12-08 | Klaim paket hilang SIM-1002 disetujui sebesar Rp4.264.650. Dana masuk dalam 3-7 hari kerja. |
| 3 | 2026-12-14 | Banding Anda untuk SIM-1005 ditolak karena bukti kondisi barang sebelum dikirim tidak dilampirkan. |
| 4 | 2026-12-12 | Banding Anda untuk SIM-1006 disetujui. |
| 5 | 2026-12-18 | Setelah peninjauan ulang, banding Anda untuk SIM-1006 ditolak. Dana dikembalikan kepada pembeli. |
| 6 | 2026-12-17 | Kabar baik! Untuk kasus SIM-1008 kami berpihak kepada toko Anda. |
| 7 | 2026-12-19 | Mohon maaf atas ketidaknyamanannya. Laporan SIM-1010 sudah kami teruskan ke tim terkait dan akan diprioritaskan. |
| 8 | 2026-12-22 | Klaim barang rusak SIM-1015 disetujui sebesar Rp320.000. Dana masuk dalam 3-7 hari kerja. |

## 10. Surat dan gerbang persetujuan

**Isi surat** dirakit kode dari lima bagian: perihal, narasi, rincian rupiah dengan nomor baris laporan, daftar bukti, dan dasar aturan. Hanya narasi yang boleh ditulis AI atau diubah penjual.

**Narasi tidak boleh memuat angka** (`[0-9]`) atau "Rp". Angka hanya datang dari database. Aturan ini berlaku untuk AI dan penjual, sehingga nominal di surat selalu sama dengan nominal yang disetujui.

**Sidik** = SHA-256 dari `kasus_id`, `versi`, `cara`, `nominal`, dan `isi`, masing-masing diawali panjangnya. `cara` ditentukan oleh mode ruang.

**Urutan setujui dan kirim**, dalam satu transaksi:

1. Kunci baris kasus (`SELECT … FOR UPDATE`). Status harus `siap`, dan tidak ada `jalan` yang aktif. Bila ada: `agen_sedang_jalan`.
2. Surat harus versi terbaru dan sidiknya sama dengan yang dilihat penjual. Bila tidak: `surat_berubah`.
3. Jalankan ulang mesin aturan. Bila putusannya bukan `Layak` dengan nominal yang sama: batalkan dan perbarui kasus.
4. Simpan `persetujuan`. Status jadi `disetujui`, pelaku `penjual`.

Setelah itu server membuat `jalan` berjenis `kirim`. Alat `kirim_surat` berjalan sebagai langkah agen yang terlihat, dalam transaksi kedua: pastikan izin masih ada, simpan `kiriman`, status jadi `terkirim`, pelaku `agen`. Bila langkah ini gagal di tengah, mengulanginya aman karena `kiriman.surat_id` unik.

Persetujuan bisa dibatalkan selama belum terkirim.

## 11. Deploy

| Hal | Nilai |
|---|---|
| Hosting | Vercel Hobby, wilayah `sin1` (Singapura) |
| Database | Neon Free, `aws-ap-southeast-1`, alamat `-pooler`, maks. 3 koneksi per proses |
| Statis | `web/dist` |
| Fungsi | `api/index.rs`, `maxDuration` 120 |
| Jadwal | Sekali sehari ke `/api/tugas/bersih` |
| Migrasi | `cargo run --bin migrasi`, dijalankan manusia sebelum deploy |

Variabel lingkungan: `DATABASE_URL`, `GEMINI_API_KEY`, `MODEL_AI=gemini-3.5-flash-lite`, `AI_AKTIF=1`, `CRON_SECRET`. Proyek Google-nya tanpa *billing*, jadi tidak ada tagihan. Batas nominal di tabel `anggaran_ai` tetap ada supaya aman bila kelak pindah ke paket berbayar.

**Jalan cadangan bila runtime Rust Vercel gagal di tugas 1:** `bin/lokal.rs` adalah server `axum` biasa. Bungkus dengan Docker, jalankan di Cloud Run atau Render, lalu arahkan `/api` dari Vercel ke sana. Kode lain tidak berubah.

**Yang belum terverifikasi:** aliran SSE lewat `vercel_runtime`, `sqlx` lewat PgBouncer milik Neon, dan waktu mulai dingin. Ketiganya diuji di tugas 1.

## 12. Keamanan

| Ancaman | Penanganan |
|---|---|
| Menebak data ruang lain | Token acak 256 bit di *cookie* `HttpOnly`, `Secure`, `SameSite=Lax`. Kunci asing gabungan. Data ruang lain dijawab 404 |
| Permintaan palsu dari situs lain | Selain `GET`, header `Origin` harus sama dengan host |
| Bom zip dan berkas raksasa | Jumlah ukuran asli di direktori zip dihitung sebelum dibuka, lalu dihitung lagi tiap entri dibaca |
| Isi berkas atau pesan berisi HTML | React tidak pernah memakai `dangerouslySetInnerHTML`. Surat ditampilkan sebagai teks |
| Instruksi jahat di pesan | Lihat AI Engineering bagian 7 |
| Anggaran AI dihabiskan orang | Batas per ruang, 150 percobaan per sidik alamat IP per 24 jam (bertahan walau ruang dihapus), batas total per hari kuota Gemini (berganti 15.00 WIB), dan maks. 30 ruang baru per jam per alamat IP |
| Data pribadi | Telepon dan email disamarkan. Berkas laporan tidak disimpan. Hapus otomatis 24 jam |
| Rahasia bocor | Hanya di variabel Vercel. `.env` masuk `.gitignore`. Log tidak memuat teks pesan |

Header: `Content-Security-Policy: default-src 'self'; img-src 'self' data: blob:; frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`.

Pembatasan 30 ruang per jam disimpan di memori proses. Batas ini longgar bila Vercel menjalankan beberapa proses, tetapi batas biaya di database tetap menahan.

## 13. Pengujian

| Lapis | Alat | Yang dibuktikan |
|---|---|---|
| Unit | `cargo test --lib` | Uang, kalender, lima aturan, enam jebakan, pengurai |
| Database | `cargo test --test '*'` dengan Postgres di Docker | Isolasi ruang, gerbang, kirim sekali, lanjut setelah putus |
| Agen tiruan | Klien AI palsu berisi balasan rekaman | Putaran, batas langkah, galat jaringan, pembajakan |
| Alur penuh | Playwright | Toko contoh sampai "kembali", lebar 360 px, papan ketik |
| Evaluasi | `cargo run --bin evaluasi` | 40 kasus terhadap AI polos, memakai API sungguhan |
| Asap | `curl` ke alamat produksi | Setelah tiap deploy |
