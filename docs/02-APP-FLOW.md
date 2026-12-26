# 02. App Flow

Turunan dari [PRD](01-PRD.md). Kode `F-xx` merujuk ke kebutuhan di sana.

## 1. Peta layar

Tiga halaman dan dua panel. Tidak ada halaman login.

| Rute | Layar | Isi |
|---|---|---|
| `/` | **Meja kerja** | Angka utama, daftar kasus, tombol periksa |
| `/data` | **Data** | Unggah laporan, tempel pesan, daftar yang sudah masuk |
| `/kasus/:id` | **Kasus** | Bukti, surat, persetujuan, riwayat |
| panel | **Jejak agen** | Rencana dan langkah agen, muncul di Meja kerja dan Kasus |
| panel | **Simulasi** | Maju hari, balasan platform, pencairan |

## 2. Alur utama

```mermaid
flowchart TD
  A[Buka aplikasi] --> B{Ruang sudah ada isinya?}
  B -- Belum --> C[Pilih: toko contoh atau data sendiri]
  B -- Sudah --> M[Meja kerja]
  C -- Toko contoh --> M
  C -- Data sendiri --> D[Unggah laporan, tempel pesan]
  D --> M
  M --> P[Tekan Periksa laporan]
  P --> R[Agen menulis rencana]
  R --> S[Agen menyelidiki tiap kasus]
  S --> H{Putusan mesin aturan}
  H -- Layak --> L[Surat disusun]
  H -- Bukti kurang --> T[Ditahan, agen bertanya]
  H -- Belum jatuh tempo --> W[Menunggu]
  H -- Potongan sah --> N[Tidak ditagih, alasan tampil]
  T -- Penjual menjawab --> H
  W -- Tanggal lewat --> H
  L --> G{Penjual menyetujui?}
  G -- Ubah narasi --> L
  G -- Jangan tagih --> X[Ditutup dengan alasan]
  G -- Setuju --> K[Agen mengirim]
  K --> O{Balasan platform}
  O -- Setuju --> J[Dijanjikan]
  O -- Tolak --> Q[Penjual pilih: banding lagi atau tutup]
  O -- Minta bukti --> T
  O -- Diam 14 hari kerja --> U[Surat lanjutan dan berkas sengketa]
  U --> G
  J --> V{Uang ada di laporan baru?}
  V -- Ada --> Z[Kembali]
  V -- Tidak, janji lewat --> U
```

## 3. Status kasus

| Status | Label di layar | Arti |
|---|---|---|
| `ditahan` | Butuh jawabanmu | Ada pertanyaan atau bukti yang kurang |
| `menunggu` | Menunggu janji | Uang dijanjikan, tanggalnya belum lewat |
| `tidak_ditagih` | Potongan sah | Tidak layak ditagih. Alasannya tampil |
| `siap` | Siap ditinjau | Layak ditagih, menunggu persetujuan |
| `disetujui` | Disetujui | Izin sudah ada, belum terkirim |
| `terkirim` | Terkirim | Menunggu tanggapan platform |
| `tanpa_jawaban` | Platform diam | Lewat 14 hari kerja |
| `dijanjikan` | Platform setuju | Uang belum terlihat di laporan |
| `ditolak_platform` | Ditolak platform | Penjual memilih langkah berikutnya |
| `kembali` | Uang kembali | Terbukti di laporan |
| `ditutup` | Ditutup | Dihentikan penjual |

```mermaid
stateDiagram-v2
  [*] --> ditahan
  [*] --> menunggu
  [*] --> tidak_ditagih
  [*] --> siap
  ditahan --> siap
  ditahan --> menunggu
  ditahan --> tidak_ditagih
  menunggu --> siap
  menunggu --> ditahan
  menunggu --> tidak_ditagih
  menunggu --> kembali
  tidak_ditagih --> ditahan
  tidak_ditagih --> menunggu
  tidak_ditagih --> siap
  siap --> disetujui: penjual
  siap --> terkirim: dikirim sendiri oleh penjual
  siap --> ditahan
  siap --> menunggu
  siap --> tidak_ditagih
  disetujui --> siap: izin dibatalkan
  disetujui --> terkirim
  terkirim --> tanpa_jawaban
  terkirim --> dijanjikan
  terkirim --> ditolak_platform
  terkirim --> ditahan: minta bukti
  terkirim --> kembali
  tanpa_jawaban --> siap: surat lanjutan
  tanpa_jawaban --> dijanjikan
  tanpa_jawaban --> ditolak_platform
  tanpa_jawaban --> kembali
  dijanjikan --> kembali
  dijanjikan --> siap: janji lewat
  ditolak_platform --> siap: penjual
  ditutup --> ditahan: penjual membuka lagi
  kembali --> [*]
```

Selain panah di atas, penjual boleh memindahkan status apa pun ke `ditutup`, kecuali `kembali`. Semua perpindahan lain ditolak.

## 4. Layar

### 4.1 Pertama kali buka

```
+--------------------------------------------------------------+
| Penagih Hak                                                   |
|                                                               |
|  Potongan mana yang salah, dan berapa yang bisa ditagih?      |
|                                                               |
|  [ Coba dengan toko contoh ]   [ Pakai laporan saya ]         |
|                                                               |
|  Tanpa akun. Data dihapus otomatis setelah 24 jam.            |
|  Semua pesan, gambar, dan rincian pesanan yang diperiksa      |
|  dibaca Gemini dari Google, paket gratis. Google boleh        |
|  memakainya untuk memperbaiki produknya. Jangan tempel data   |
|  pribadi pembeli.                                             |
+--------------------------------------------------------------+
```

Dalam mode tanpa AI, kalimat tentang Gemini tidak ditampilkan. Bila cookie hilang di tengah alur, layar ini muncul lagi dengan penjelasan dan "Mulai lagi di bawah."

### 4.2 Meja kerja

```
+--------------------------------------------------------------+
| Penagih Hak         Data   |  Toko contoh, 28 Des 2026  [...] |
+--------------------------------------------------------------+
|  Bisa ditagih sekarang                                        |
|  Rp6.088.000                          [ Periksa laporan ]     |
|  Sedang ditagih Rp0 · Kembali Rp0 · Butuh jawabanmu 3         |
+------------------------------------------+-------------------+
|  Perlu kamu                              |  Jejak agen        |
|  ! SIM-1007  Rp24.000   sisa 4 hari      |  Rencana 3/5       |
|    Butuh foto timbangan                  |  v Baca 8 pesan    |
|  ! SIM-1010  Rp19.000                    |  v Cari potongan   |
|    Belum ada keputusan banding           |  > Selidiki 1006   |
|                                          |    Banding dibatal-|
|  Siap ditinjau                           |    kan 18 Des.     |
|    SIM-1002  Rp4.050.250  Tagih janji    |    Tidak ditagih.  |
|    SIM-1001  Rp1.953.000  Pasal 14       |                    |
|                                          |                    |
|  Potongan sah (4)  [ lihat alasannya ]   |                    |
+------------------------------------------+-------------------+
```

Urutan daftar: tenggat terdekat dulu, lalu rupiah terbesar.

### 4.3 Kasus dan gerbang persetujuan

```
+--------------------------------------------------------------+
| < Meja kerja      SIM-1001            Siap ditinjau           |
|  Rp1.953.000  Banding menang, ongkir retur tetap dipotong     |
+-----------------------------+--------------------------------+
|  Bukti                      |  Surat keberatan                |
|  1 Laporan, baris 2         |  Kepada: Platform tiruan        |
|    Ongkir pengembalian      |                                 |
|    -Rp1.953.000             |  [narasi, bisa diubah]          |
|  2 Pesan 15 Des             |                                 |
|    "Banding Anda untuk      |  Diminta kembali: Rp1.953.000   |
|     SIM-1001 disetujui..."  |  Dasar: Permendag 19/2026       |
|  3 Aturan Shopee            |  Pasal 14 ayat (5) dan (6)      |
|    dicek 26 Des 2026        |                                 |
+-----------------------------+--------------------------------+
|  Kamu menagih  Rp1.953.000                                    |
|  Kepada        Platform tiruan                                |
|  Buktinya      "Banding Anda untuk SIM-1001 disetujui..."     |
|                                                               |
|  Yang akan terjadi: surat ini dikirim ke platform tiruan.     |
|  Batas tanggapan 14 hari kerja: 19 Jan 2027.                  |
|  [ Setujui dan kirim ]  [ Salin ]  [ Unduh ]  [ Jangan tagih ]|
+--------------------------------------------------------------+
```

**Ringkasan izin.** Rupiah, penerima, dan bukti utama tampil tepat di atas tombol setuju. Ketiganya dan tombolnya harus terlihat bersamaan tanpa menggulir di layar 360 × 640 px, karena di ponsel kolom bukti dan surat bertumpuk dan mudah terlewat.

- Ketiganya diambil dari surat yang sedang ditinjau, jadi tidak bisa berbeda dari isi yang disetujui.
- Bukti utama adalah kutipan pesan yang memutuskan kasus. Kasus tanpa pesan menampilkan baris laporannya.
- Kutipan lebih dari dua baris dipotong, dengan tautan "lihat lengkap".
- Persetujuan diberikan satu per satu. Tidak ada tombol "setujui semua", termasuk di meja kerja.

Tombol setuju menyebut akibatnya, bukan hanya "OK". Setelah ditekan, panel jejak menampilkan langkah `kirim_surat` milik agen.

### 4.4 Kasus yang ditahan

Bagian surat diganti dengan satu pertanyaan dan satu cara menjawab:

| Kebutuhan | Pertanyaan | Cara menjawab |
|---|---|---|
| `keputusan` | "Apakah ada pesan yang menyatakan hasil banding SIM-1010?" | Tempel pesan |
| `arti_pesan` | "Apa arti pesan ini?" beserta kutipannya | Pilih satu: disetujui, ditolak, bukan keputusan |
| `nominal` | "Berapa rupiah yang disetujui?" | Isi angka |
| `foto_timbangan` | "Unggah foto paket di atas timbangan sebelum 1 Jan 2027." | Unggah foto |
| `laporan_agustus_september` | "Unggah laporan 1 Agustus sampai 30 September 2026." | Unggah berkas |
| `pilihan_lewat_tenggat` | "Batas klaim 30 hari sudah lewat 16 hari. Tetap ajukan keberatan tertulis?" | Ya atau tidak |
| `cek_laporan` | "Jumlah komponen pesanan ini tidak sama dengan totalnya. Cek rinciannya di Seller Centre, lalu pilih." | Angkanya benar, atau tutup kasus |
| `bukti_platform` | "Platform meminta bukti tambahan:" beserta kutipannya | Unggah foto, lalu tandai sudah dilampirkan |

### 4.5 Data

Dua kotak: laporan (`.xlsx`) dan pesan (tempel teks atau gambar). Di bawahnya, daftar yang sudah masuk beserta hasil baca: periode, jumlah pesanan, peringatan, dan arti tiap pesan yang bisa dikoreksi.

## 5. Keadaan khusus

| Keadaan | Yang tampil |
|---|---|
| Berkas ekspor pesanan masuk ke kotak laporan | Dikenali dari kolomnya dan diterima sebagai ekspor pesanan |
| Kolom wajib tidak ada | Nama kolom yang hilang dan langkah unduh ulang dari Seller Centre |
| Berkas > 4 MB atau > 2.000 pesanan | "Unduh per minggu, lalu unggah satu per satu." |
| Berkas yang sama diunggah lagi | "Laporan ini sudah masuk." Tidak ada data ganda |
| Jumlah komponen tidak sama dengan total | Peringatan kuning. Kasus dari pesanan itu ditahan |
| Koneksi putus saat agen bekerja | "Tersambung lagi, melanjutkan dari langkah 7." |
| AI mati atau anggaran habis | Label "Mode tanpa AI". Mesin aturan tetap jalan, pesan yang tidak jelas ditanyakan ke penjual |
| Ruang sudah dihapus | "Data ini sudah dihapus otomatis." Tombol mulai lagi |
| Tidak ada potongan salah | "Tidak ada yang perlu ditagih dari 212 pesanan." Bukan layar kosong |
| Dua tab menyetujui surat yang sama | Tab kedua menampilkan "Surat ini sudah terkirim." |

## 6. Teks antarmuka

- Pakai "kamu", kalimat pendek, dan kata sehari-hari.
- Tombol menyebut hasilnya: "Setujui dan kirim", bukan "Submit".
- Jangan menulis "pasti", "dijamin", atau "menang" sebagai janji.
- Setelah 14 hari kerja tanpa jawaban di jalur Pasal 14: "Keberatanmu dianggap diterima secara administratif. Uangnya belum tentu otomatis kembali."
- Istilah teknis tidak tampil: tidak ada "token", "tool", atau "LLM". Tulis "AI" dan "langkah".
