# Penagih Hak

> Kamu sudah menang banding, tapi uangmu tetap dipotong. Agen AI ini mencocokkan potongan di laporan penghasilan dengan keputusan dan aturan platform, menyiapkan tagihan untuk yang salah, dan menolak menagih yang memang sah.

Untuk pemilik toko online kecil di Shopee yang mengurus keuangannya sendiri. Aplikasi web, tanpa login. Penagih Hak bukan produk resmi Shopee, tidak tersambung ke sistem Shopee, dan bukan nasihat hukum.

**Aplikasi:** <!-- TAUTAN_APLIKASI -->

## Fitur

- **Masukkan data:** unggah laporan penghasilan dan ekspor pesanan (`.xlsx`), tempel teks email atau chat, atau unggah tangkapan layar pesan. Nomor telepon dan email di teks disamarkan sebelum disimpan.
- **Lima pemeriksaan:** banding menang tapi ongkir retur tetap dipotong, biaya pada pesanan gagal, klaim disetujui yang belum cair, PPh 22 1-5 Agustus 2026 yang belum kembali, dan selisih ongkir.
- **Agen yang terlihat bekerja:** satu tombol, lalu rencana, tiap langkah, alasan, dan hasilnya tampil. Rupiah, status, dan tenggat dihitung kode, bukan AI.
- **Berani tidak menagih:** potongan yang sah ditolak dengan alasan. Kalau bukti kurang, kasus ditahan dan kamu ditanya.
- **Kamu yang memutuskan:** surat hanya terkirim setelah kamu menyetujui isinya yang persis itu. Bisa juga disalin, diunduh, dikirim sendiri, atau tidak ditagih.
- **Pengawalan:** hitung 14 hari kerja, baca balasan, susun surat lanjutan dan berkas sengketa, lalu cek uangnya benar masuk di laporan.
- **Tetap jalan tanpa AI:** bila AI mati atau kuotanya habis, mesin aturan menyelesaikan pemeriksaan dengan label "Mode tanpa AI".

### Batas yang perlu kamu tahu

- Data contoh di sini sintetis. Aplikasi belum pernah diuji dengan laporan Shopee asli.
- Surat hanya "dikirim" ke platform tiruan di toko contoh. Untuk data sendiri, kamu yang mengirimnya.
- Jatah gratis Gemini (15 panggilan per menit, 500 per hari) dipakai bersama semua pengunjung.
- Di paket gratis, Google boleh memakai masukan dan keluaran AI untuk memperbaiki produknya, dan peninjau manusia bisa membacanya ([ketentuan](https://ai.google.dev/gemini-api/terms)). Jangan tempel data pribadi pembeli. Penyamaran telepon dan email tidak berlaku untuk isi gambar.

Hasil evaluasi: [uji/HASIL.md](uji/HASIL.md).

## Tech stack

| Bagian | Pilihan |
|---|---|
| Server | Rust (edisi 2024), `axum`, `tokio`, `sqlx` |
| Laporan Excel | `calamine`, `rust_xlsxwriter` |
| AI | Gemini `gemini-3.5-flash-lite` lewat `generateContent` |
| Database | PostgreSQL (Neon di produksi) |
| Antarmuka | React 19, TypeScript, Vite 8 |
| Uji | `cargo test`, Playwright |
| Hosting | Vercel (runtime Rust, Beta) |

## Prasyarat

- Git
- Rust 1.101 atau lebih baru ([rustup](https://rustup.rs)). Di Windows juga perlu Visual Studio Build Tools (C++).
- Node.js 22.12 atau lebih baru (atau 20.19+), beserta npm
- PostgreSQL 17 atau lebih baru: lewat Docker (`compose.yaml`), atau Postgres yang sudah terpasang
- Kunci API Gemini, opsional. Tanpa kunci, aplikasi jalan dalam mode tanpa AI.

## Variabel lingkungan

Salin `.env.example` menjadi `.env`. Untuk mencoba di laptop, isinya tidak perlu diubah.

| Variabel | Isi |
|---|---|
| `DATABASE_URL` | Alamat Postgres. Wajib. Bawaan: database `penagih` di port 5433 |
| `GEMINI_API_KEY` | Kunci dari Google AI Studio. Kosong berarti tanpa AI |
| `MODEL_AI` | Bawaan `gemini-3.5-flash-lite` |
| `AI_AKTIF` | `0` mematikan AI walau kunci terisi |
| `CRON_SECRET` | Rahasia untuk tugas harian penghapus data (`/api/tugas/bersih`). Kosong berarti rute itu tertutup |
| `AI_REKAMAN` | Khusus uji di build debug: `1` memakai balasan rekaman untuk toko contoh |
| `EVALUASI_COMMIT` | Khusus `--bin evaluasi` bila sumbernya bukan repo git |

## Cara mulai

Perintahnya sama di PowerShell (Windows) dan di terminal macOS/Linux. Sudah dicoba di Windows 11. Di macOS dan Linux belum dicoba.

```sh
git clone https://github.com/Faiz7557/GDGOC1.git
cd GDGOC1
cp .env.example .env
```

Siapkan database. Dengan Docker (belum dicoba):

```sh
docker compose up -d
```

Atau pakai Postgres sendiri: buat database kosong, lalu sesuaikan `DATABASE_URL` di `.env`, misalnya `postgres://postgres:SANDI@127.0.0.1:5432/penagih`.

Jalankan server (biarkan terminal ini terbuka):

```sh
cargo run --bin migrasi
cargo run --bin lokal
```

Jalankan antarmuka di terminal kedua, dari folder proyek:

```sh
cd web
npm ci
npm run dev
```

Buka <http://localhost:5173>. Server API ada di `http://127.0.0.1:3000` dan diteruskan otomatis oleh Vite.

## Contoh pakai

1. Klik **Coba dengan toko contoh**.
2. Klik **Periksa laporan** dan ikuti langkah agen. Yang bisa ditagih pada data contoh: Rp6.088.000 dengan AI, atau Rp6.059.500 tanpa AI.
3. Buka kasus SIM-1001 (banding menang, ongkir retur Rp1.953.000 tetap dipotong). Cek bukti dan suratnya, lalu klik **Setujui dan kirim**.
4. Di panel **Simulasi**, majukan 15 hari kerja. Platform diam, dan surat lanjutan beserta berkas sengketa bisa disusun.
5. Setujui surat lanjutan, klik **Balas: setuju**, lalu **Cairkan dananya** (tanpa AI, kamu diminta memilih arti balasan platform dulu). Kasus menjadi "Uang kembali" karena uangnya ada di laporan.

Untuk mencoba unggah sendiri, pakai berkas di folder [`contoh/`](contoh/).

Alur di atas bisa diperiksa otomatis lewat HTTP selagi server jalan (butuh bash, curl, dan Node; di Windows pakai Git Bash):

```sh
bash tests/alur.sh
```

## Akun demo

Tidak perlu akun. Buka aplikasi, lalu klik **Coba dengan toko contoh**. Tiap peramban punya ruang sendiri, dan datanya kedaluwarsa setelah 24 jam. Kamu juga bisa menghapusnya kapan saja lewat **Hapus semua data**.

## Lisensi dan pengakuan

[MIT](LICENSE), Tim Penagih Hak, 2026.

**Pemakaian AI:**

| Model | Peran |
|---|---|
| Claude Opus 5.6 | Orkestrasi dan peninjauan |
| Claude Sonnet 5.6 | Penulisan kode |
| Gemini 3.5 Flash-Lite | Bagian dari produk, juga dipakai saat uji |

Set evaluasi dibuat AI, dan 10 dari 40 kunci jawabannya diperiksa satu anggota tim. Manusia mengerjakan keputusan produk, pemilihan model, pemeriksaan kunci, dan persetujuan rilis.

Dasar aturan: [Permendag 19/2026](https://pasal.id/peraturan/permen/permendag-no-19-tahun-2026) dan artikel pusat edukasi penjual Shopee. Tautannya tercantum di aplikasi dan di [docs/01-PRD.md](docs/01-PRD.md).
