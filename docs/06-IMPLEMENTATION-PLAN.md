# Penagih Hak Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplikasi web tanpa login yang menemukan potongan salah di laporan Shopee, menyiapkan tagihannya, dan hanya mengirim setelah penjual menyetujui isi yang persis sama.

**Architecture:** Satu fungsi Rust (`axum`) di Vercel melayani API dan aliran langkah agen, React statis di depannya, Postgres Neon di belakangnya. LLM memilih langkah lewat alat. Mesin aturan murni menentukan rupiah dan status, dan database menolak kiriman tanpa izin.

**Tech Stack:** Rust 1.101 (edisi 2024), axum 0.8, vercel_runtime 2.4, sqlx 0.9, calamine 0.41, React 19, Vite 8, TypeScript 7, Tailwind 4, Playwright 1.66, Postgres 17, Gemini 3.5 Flash-Lite (semula gpt-6-luna; diganti 26 Desember 2026, lihat AI Engineering bagian 2).

**Spec:** [PRD](01-PRD.md), [App Flow](02-APP-FLOW.md), [TRD](03-TRD.md), [Skema database](04-DATABASE-SCHEMA.md), [AI Engineering](05-AI-ENGINEERING.md). Bila rencana ini bertentangan dengan spesifikasi, spesifikasi yang menang.

---

## 1. Skema agen

| Peran | Model | Effort | Tugas | Tidak boleh |
|---|---|---|---|---|
| **Orkestrator** | Opus 5.6 | high | Membaca spesifikasi, membagikan tugas, memutuskan hal yang ambigu, mencatat di buku kemajuan | Menulis kode produk |
| **Pelaksana** | Sonnet 5.6 | medium | Mengerjakan satu tugas dari uji gagal sampai *commit* | Mengubah `docs/`, memanggil agen lain, *push* |
| **Penilai** | Opus 5.6 | high | Memeriksa satu *diff* terhadap spesifikasi dan mutu kode | Mengubah berkas |
| **Pembuat soal** | Sonnet 5.6 | medium | Menulis kasus evaluasi di tugas 17 | Membuka `src/`, TRD bagian 6, atau toko contoh |

```mermaid
sequenceDiagram
  participant O as Orkestrator
  participant P as Pelaksana
  participant N as Penilai
  O->>O: catat commit awal, siapkan ringkasan tugas
  O->>P: satu tugas, antarmuka, batasan
  P->>P: uji gagal, tulis kode, uji lulus, commit
  P-->>O: status, commit, hasil uji, keraguan
  O->>N: ringkasan tugas, laporan, diff
  N-->>O: sesuai spesifikasi? mutu cukup?
  alt ada temuan penting
    O->>P: perbaiki
  else bersih
    O->>O: tulis di buku kemajuan, tugas berikutnya
  end
```

**Aturan main**

- Satu pelaksana pada satu waktu. Tugas saling memakai antarmuka, jadi kerja paralel hanya menambah konflik.
- Tiap pelaksana mulai dengan konteks baru dan hanya menerima tugasnya, antarmuka yang dipakai, dan bagian 2 dokumen ini.
- Pelaksana yang gagal tiga kali diganti Opus 5.6 untuk tugas itu saja.
- Orkestrator berhenti dan bertanya hanya untuk: menghapus data, rahasia, *push* atau publikasi, dan rencana yang terbukti salah.
- Tiap *milestone* ditutup dengan gerbang di bagian 5.

**Berkas agen**, dibuat di tugas 1:

```markdown
<!-- .claude/agents/pelaksana.md -->
---
name: pelaksana
description: Mengerjakan satu tugas dari docs/06-IMPLEMENTATION-PLAN.md sampai commit.
model: claude-sonnet-5-6
effort: medium
tools: Read, Write, Edit, Bash, Glob, Grep
---
Kerjakan hanya tugas yang diberikan. Tulis uji dulu dan pastikan gagal, baru kodenya.
Perubahan paling kecil yang meluluskan uji. Jangan menambah berkas, abstraksi, atau pustaka di luar tugas.
Jangan mengubah docs/ dan jangan push. Jangan melemahkan atau melewati uji supaya lulus.
Laporkan: status, commit, perintah uji beserta hasilnya, dan hal yang kamu ragukan.
```

```markdown
<!-- .claude/agents/penilai.md -->
---
name: penilai
description: Menilai satu diff terhadap spesifikasi dan mutu kode. Hanya membaca.
model: claude-opus-5-6
effort: high
tools: Read, Glob, Grep, Bash
---
Bandingkan diff dengan ringkasan tugas dan spesifikasi yang dirujuk. Jangan mengubah berkas.
Cari: kebutuhan yang tidak dikerjakan, uji yang tidak membuktikan apa pun, kueri tanpa ruang_id,
angka dari LLM yang dipercaya, dan kode berlebih. Beri dua putusan: sesuai spesifikasi, mutu.
```

Sesi orkestrator dijalankan dengan `claude --model claude-opus-5-6 --effort high`. Variabel `CLAUDE_CODE_EFFORT_LEVEL` harus kosong, karena nilainya mengalahkan `effort` di berkas agen ([dokumentasi](https://code.claude.com/docs/en/sub-agents.md)). Cek model tiap agen lewat `/tasks`.

## 2. Global Constraints

- Rupiah selalu `Rupiah(i64)`. Tidak ada `f32` atau `f64` untuk uang.
- `aturan.rs`, `uang.rs`, `kalender.rs` tidak mengimpor `sqlx`, `reqwest`, atau `tokio`.
- Setiap kueri ke tabel milik ruang menyaring `ruang_id`. Data ruang lain dijawab 404.
- LLM hanya mengubah data lewat alat di AI Engineering bagian 5.
- Narasi surat tidak memuat angka atau "Rp".
- Tidak ada pustaka baru di luar TRD bagian 3 tanpa keputusan orkestrator di buku kemajuan.
- Nama tipe, tabel, dan rute memakai bahasa Indonesia seperti di TRD. Komentar hanya menjelaskan "kenapa".
- Teks antarmuka mengikuti App Flow bagian 6 dan larangan di PRD bagian 9.
- Semua data uji rekaan, dengan nomor pesanan berawalan `SIM-` atau `UJI-`.
- Rahasia hanya di `.env` (diabaikan git) atau variabel Vercel. Agen tidak menulis nilai rahasia.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan uji terkait harus lulus sebelum *commit*.
- Disk C: tinggal ±16 GB. Pakai `[profile.dev] debug = "line-tables-only"`, dan jalankan `cargo clean` bila sisa < 5 GB.

## 3. Review Focus

Lima hal yang tersirat di spesifikasi dan paling mungkin menggigit pengguna. Masing-masing punya uji di tugas yang disebut.

1. **Nomor pesanan tersimpan sebagai angka di Excel**, sehingga `2612280001234567` bisa berubah digit. Nomor harus utuh, atau barisnya ditolak dengan peringatan (tugas 4).
2. **Laporan mingguan dan bulanan yang tumpang tindih.** Potongan yang sama tidak boleh dihitung dua kali (tugas 5).
3. **Server berjalan di UTC.** Pukul 00.30 WIB tidak boleh masih dianggap kemarin (tugas 3).
4. **Pesan tanpa nomor pesanan, atau satu tempelan berisi beberapa pesan.** Aplikasi bertanya, bukan menebak (tugas 9).
5. **Penjual menekan "Setujui dan kirim" dua kali.** Hanya satu surat yang keluar, dan layar kedua tidak menampilkan galat menakutkan (tugas 11).

## 4. Yang hanya bisa dikerjakan manusia

| Kapan | Hal |
|---|---|
| Sebelum tugas 1 | Nyalakan Docker Desktop. Kosongkan disk sekitar 10 GB |
| Tugas 1 | Buat proyek Neon di Singapura. Masuk ke Vercel lewat `npx vercel login`. Isi `DATABASE_URL` dan `CRON_SECRET` di Vercel dan `.env` |
| Tugas 8 | Isi `OPENAI_API_KEY`. Pasang batas US$10 di dasbor OpenAI |
| Tugas 17 | Periksa 10 kunci jawaban dengan tangan |
| Tugas 19 | Setujui repositori dibuat publik dan deploy produksi |
| Bila bisa | Cari satu laporan Shopee asli yang sudah disamarkan |

## 5. Milestone dan gerbang

| Milestone | Tugas | Gerbang |
|---|---|---|
| M0 Fondasi | 1–3 | `/api/sehat` menjawab dari alamat Vercel dan membaca Neon |
| M1 Mesin | 4–7 | 13 kasus toko contoh persis seperti TRD bagian 9 dalam mode tanpa AI: Rp6.059.500 |
| M2 Agen | 8–12 | Lewat `curl`: periksa, setujui, kirim, diam, surat lanjutan, kembali. Rp6.088.000 dengan AI |
| M3 Antarmuka | 13–16 | Playwright menempuh alur yang sama di layar 360 px |
| M4 Pembuktian | 17–19 | Target evaluasi tercapai atau dilaporkan apa adanya. Asap produksi lulus |

Kalau waktu habis, pangkas dengan urutan: F-06 gambar, `selisih_ongkir`, `pph_agustus`. Mengubah cakupan berarti memperbarui kunci jawaban toko contoh juga.

---

## M0 Fondasi

### Task 1: Kerangka dan deploy uji

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `.env.example`, `compose.yaml`, `vercel.json`, `api/index.rs`, `src/lib.rs`, `src/bin/lokal.rs`, `src/galat.rs`, `.claude/agents/pelaksana.md`, `.claude/agents/penilai.md`, `web/index.html` (sementara)
- Test: `tests/sehat.rs`

**Interfaces:**
- Produces: `pub struct Keadaan { pub db: sqlx::PgPool }` (`Clone`), `pub fn aplikasi(k: Keadaan) -> axum::Router`, `pub async fn keadaan_dari_env() -> Result<Keadaan, Galat>`, `pub enum Galat` dengan `IntoResponse` yang menghasilkan `{"kode","pesan"}` sesuai TRD bagian 8.

- [ ] **Step 1:** `git init` di `penagih-hak/`, cabang `main` berisi `docs/`, lalu cabang kerja `bangun`. Pastikan `git status` tidak memuat folder induk.
- [ ] **Step 2: Uji gagal** di `tests/sehat.rs`

```rust
#[sqlx::test(migrations = false)]
async fn sehat_membaca_database(db: PgPool) {
    let (kode, badan) = minta(aplikasi(Keadaan { db }), "GET", "/api/sehat").await;
    assert_eq!(kode, 200);
    assert_eq!(badan["database"], true);
}
#[sqlx::test(migrations = false)]
async fn rute_tak_dikenal_json(db: PgPool) {
    let (kode, badan) = minta(aplikasi(Keadaan { db }), "GET", "/api/tidak-ada").await;
    assert_eq!((kode, badan["kode"].as_str()), (404, Some("tidak_ada")));
}
```

`minta` adalah pembantu uji di `tests/bersama/mod.rs` yang memakai `tower::ServiceExt::oneshot`.

- [ ] **Step 3:** `docker compose up -d` (gambar `postgres:17-alpine`), lalu `cargo test --test sehat`. Harus gagal.
- [ ] **Step 4:** Tulis kodenya. `api/index.rs` hanya memanggil `aplikasi` lewat `VercelLayer`. `bin/lokal.rs` mendengarkan `127.0.0.1:3000`. Tambahkan rute sementara `GET /api/uji-alir` yang mengirim tiga event SSE berjarak satu detik.
- [ ] **Step 5:** `vercel.json`: `outputDirectory` `web/dist`, `regions` `["sin1"]`, `functions."api/index.rs".maxDuration` 120, `/api/(.*)` ke `/api/index`, sisanya ke `/index.html`, dan `crons` harian ke `/api/tugas/bersih`.
- [ ] **Step 6: Deploy pratinjau** dengan `npx vercel deploy` setelah manusia masuk. Buktikan tiga hal dan catat angkanya di buku kemajuan:
  - `curl <alamat>/api/sehat` membalas `"database": true` lewat Neon `-pooler`, 20 kali berturut-turut tanpa galat *prepared statement*;
  - `curl -N <alamat>/api/uji-alir` menampilkan event satu per satu, bukan sekaligus;
  - waktu mulai dingin setelah 15 menit diam.
- [ ] **Step 7:** Bila aliran tidak bertahap: pakai `vercel_runtime::axum::stream_response`. Bila tetap gagal, peramban memanggil `lanjut` berulang dan membaca `GET /jalan/{id}`. Bila Rust di Vercel gagal sama sekali: jalankan cadangan TRD bagian 11. Catat keputusannya.
- [ ] **Step 8:** Hapus `/api/uji-alir`. Commit `feat: kerangka server dan deploy uji`.

### Task 2: Uang dan kalender

**Files:** Create: `src/uang.rs`, `src/kalender.rs` (uji di berkas yang sama)

**Interfaces:**
- Produces: `Rupiah` (`Add`, `Sub`, `Neg`, `Sum`, `Ord`, `Display` → `-Rp1.953.000`), `Rupiah::baca(&str) -> Result<Rupiah, UangSalah>`, `Rupiah::dari_sel(f64) -> Result<Rupiah, UangSalah>`, `kalender::tambah_hari_kerja(NaiveDate, u32) -> NaiveDate`, `kalender::hari_ini_wib(DateTime<Utc>) -> NaiveDate`

- [ ] **Step 1: Uji gagal**

```rust
#[test] fn baca_uang() {
    for (teks, n) in [("90.000", 90000), ("-1953000", -1953000), ("Rp 33.300", 33300), ("RP -22.000\n", -22000),
                      ("(5.000)", -5000), ("-", 0), ("", 0), ("Rp4.264.650", 4264650)] {
        assert_eq!(Rupiah::baca(teks), Ok(Rupiah(n)), "{teks}");
    }
    for teks in ["1.234,50", "12.34", "abc", "1.0000"] { assert!(Rupiah::baca(teks).is_err(), "{teks}"); }
    assert!(Rupiah::dari_sel(1234.5).is_err());
    assert_eq!(Rupiah(-1953000).to_string(), "-Rp1.953.000");
}
#[test] fn hari_kerja() {
    for (mulai, n, hasil) in [("2026-12-28", 14, "2027-01-19"), ("2026-12-08", 7, "2026-12-17"),
                              ("2026-12-22", 7, "2027-01-06"), ("2027-03-05", 5, "2027-03-22")] {
        assert_eq!(tambah_hari_kerja(t(mulai), n), t(hasil));
    }
}
#[test] fn tengah_malam_wib() {
    assert_eq!(hari_ini_wib("2026-12-27T17:30:00Z".parse().unwrap()), t("2026-12-28"));
}
```

- [ ] **Step 2:** `cargo test --lib uang kalender` gagal, tulis kodenya, ulangi sampai lulus. Daftar 51 tanggal disalin dari TRD bagian 6.6, dan panjangnya diuji `assert_eq!(LIBUR.len(), 51)`.
- [ ] **Step 3:** Commit `feat: rupiah dan hari kerja`.

### Task 3: Skema dan ruang tanpa login

**Files:** Create: `migrations/0001_awal.sql`, `src/bin/migrasi.rs`, `src/db/mod.rs`, `src/db/ruang.rs`, `src/rute/mod.rs`, `src/rute/ruang.rs`. Test: `tests/skema.rs`, `tests/ruang.rs`

**Interfaces:**
- Consumes: `Keadaan`, `Galat`, `hari_ini_wib`
- Produces: ekstraktor axum `Ruang { id: Uuid, mode: Mode, hari_ini: NaiveDate }`, `db::ruang::{buat, hapus, bersihkan}`, rute `GET /ruang`, `DELETE /ruang`, `GET /tugas/bersih`

- [ ] **Step 1:** Salin blok SQL bagian 4 dari Skema database ke `migrations/0001_awal.sql` tanpa perubahan.
- [ ] **Step 2: Uji gagal** di `tests/skema.rs`, satu uji per jaminan: komponen lintas ruang ditolak, surat tidak bisa diubah, izin untuk sidik lain ditolak, kirim tanpa izin ditolak, kirim dua kali ditolak, izin yang sudah dipakai tidak bisa dicabut, dua `jalan` aktif ditolak, dan hapus ruang tidak menyisakan baris.
- [ ] **Step 3: Uji gagal** di `tests/ruang.rs`

```rust
// Peramban baru mendapat cookie HttpOnly, Secure, SameSite=Lax; kunjungan kedua memakai ruang yang sama.
async fn cookie_membuat_satu_ruang(db: PgPool)
// Di database hanya ada SHA-256 token, bukan tokennya.
async fn token_tidak_tersimpan(db: PgPool)
// POST dengan Origin lain dijawab 403 dan tidak mengubah data.
async fn origin_asing_ditolak(db: PgPool)
// Ruang lewat 24 jam: 410 dengan kode "ruang_dihapus", lalu cookie dibersihkan.
async fn ruang_kedaluwarsa(db: PgPool)
// /tugas/bersih tanpa CRON_SECRET yang benar: 404.
async fn bersih_butuh_rahasia(db: PgPool)
// Ruang ke-31 dari IP yang sama dalam satu jam: 429 "terlalu_sering".
async fn batas_ruang_per_ip(db: PgPool)
```

- [ ] **Step 4:** Tulis kodenya. Ruang dibuat saat `GET /ruang` pertama. Header keamanan dari TRD bagian 12 dipasang untuk semua balasan.
- [ ] **Step 5:** `cargo test --test skema --test ruang` lulus. Commit `feat: skema database dan ruang tanpa login`.

---

## M1 Mesin

### Task 4: Pengurai laporan penghasilan

**Files:** Create: `src/laporan.rs`, `tests/bersama/xlsx.rs` (pembuat berkas uji). Test: `tests/laporan.rs`

**Interfaces:**
- Consumes: `Rupiah`
- Produces:

```rust
pub enum Laporan { Penghasilan(Penghasilan), Pesanan(Vec<BarisPesanan>) }
pub struct Penghasilan { pub dari: Option<NaiveDate>, pub sampai: Option<NaiveDate>, pub pesanan: Vec<BarisPenghasilan>,
    pub penyesuaian: Vec<BarisPenyesuaian>, pub selisih: Vec<BarisSelisih>, pub peringatan: Vec<Peringatan> }
pub struct BarisPenghasilan { pub nomor: String, pub no_pengajuan: String, pub dibuat: Option<NaiveDate>, pub dilepas: Option<NaiveDate>,
    pub komponen: Vec<(String, Rupiah)>, pub total_cocok: bool, pub sheet: String, pub baris: u32 }
pub fn urai(isi: &[u8]) -> Result<Laporan, GalatLaporan>;
```

- [ ] **Step 1: Uji gagal**, semua berkas dibuat di memori dengan `rust_xlsxwriter`

```rust
fn format_baru_dan_lama_terbaca()          // sheet "Penghasilan - 1" + "- 2" digabung; sheet "Income" juga
fn judul_di_baris_ke_6()                   // baris judul dicari di 20 baris pertama
fn penyesuaian_dan_selisih_terbaca()       // -1 baris "Total Biaya" tidak ikut
fn nomor_pesanan_angka_tetap_utuh()        // sel angka 2612280001234567 -> "2612280001234567"
fn nomor_pesanan_terlalu_panjang_ditolak() // sel angka di atas 2^53 -> peringatan "nomor_tidak_utuh", baris dilewati
fn kolom_baru_menjadi_peringatan()         // "Biaya Ajaib" berisi angka -> peringatan menyebut namanya, total_cocok = false
fn total_tidak_cocok_ditandai()            // selisih Rp2 -> false; selisih Rp1 -> true
fn data_pembeli_tidak_terbaca()            // nama, telepon, alamat uji tidak muncul di format!("{hasil:?}")
fn kolom_wajib_hilang()                    // galat memuat "No. Pesanan"
fn bukan_xlsx_dan_bom_zip_ditolak()        // teks biasa; zip 200 MB nol -> berkas_terlalu_besar tanpa membukanya
fn baris_sku_tidak_menggandakan()          // 1 baris pesanan + 2 baris SKU -> satu BarisPenghasilan
```

- [ ] **Step 2:** Jalankan, pastikan gagal. Tulis kodenya mengikuti TRD bagian 7. Daftar kolom menjadi satu konstanta.
- [ ] **Step 3:** `cargo test --test laporan` lulus. Commit `feat: pengurai laporan penghasilan`.

### Task 5: Impor ke database dan toko contoh

**Files:** Create: `src/db/laporan.rs`, `src/rute/data.rs`, `src/simulasi.rs`, `src/bin/contoh.rs`, `contoh/*.xlsx`. Modify: `src/laporan.rs` (ekspor pesanan). Test: `tests/impor.rs`

**Interfaces:**
- Consumes: `urai`, `Ruang`
- Produces: `db::laporan::simpan(tx, ruang_id, nama, isi: &[u8]) -> Result<Ringkasan, Galat>`, `simulasi::isi_toko_contoh(tx, ruang_id)`, rute `POST /laporan`, `DELETE /laporan/{id}`, `GET /data`, `POST /ruang/contoh`

- [ ] **Step 1: Uji gagal**

```rust
async fn laporan_tumpang_tindih_tidak_ganda(db)   // mingguan lalu bulanan berisi SIM-1001: jumlah ongkir retur tetap -1953000
async fn berkas_sama_ditolak_sopan(db)            // 409 "laporan_ganda", jumlah baris tidak berubah
async fn status_dari_ekspor_pesanan(db)           // urutan unggah bebas; status "Batal" tersimpan
async fn dua_ribu_pesanan_di_bawah_sepuluh_detik(db)
async fn pesanan_ke_2001_ditolak(db)              // pesan menyebut "Unduh per minggu"
async fn toko_contoh_bisa_diulang(db)             // dua kali POST /ruang/contoh: 15 pesanan, 8 dokumen, hari_simulasi 2026-12-28
async fn ruang_lain_tidak_bisa_hapus_laporan(db)  // 404
```

- [ ] **Step 2:** Tulis kodenya. Penyisipan memakai `UNNEST` per tabel, bukan satu per satu. `bin/contoh.rs` membuat tiga berkas sesuai TRD bagian 9, dan `isi_toko_contoh` membaca berkas itu lewat jalur impor yang sama dengan pengguna.
- [ ] **Step 3:** Uji lulus. Commit `feat: impor laporan dan toko contoh`.

### Task 6: Mesin aturan

**Files:** Create: `src/aturan.rs`, `src/dasar.rs` (uji di `src/aturan.rs`)

**Interfaces:**
- Consumes: `Rupiah`, `tambah_hari_kerja`
- Produces: semua tipe di TRD bagian 5, `periksa(Jenis, &DataPesanan, NaiveDate) -> Hasil`, `dugaan(&DataPesanan) -> Vec<Jenis>`, `dasar::untuk(Jenis) -> Dasar { teks, sumber, tautan, dicek }`

```rust
pub struct DataPesanan { pub nomor: Option<String>, pub status: Option<String>, pub dibuat: Option<NaiveDate>, pub total_cocok: bool,
    pub komponen: Vec<Angka>, pub penyesuaian: Vec<Angka>, pub selisih: Option<Selisih>, pub keputusan: Vec<Keputusan>,
    pub ada_foto_timbangan: bool, pub jawaban: Jawaban, pub cakupan: Vec<(NaiveDate, NaiveDate)> }
pub struct Angka { pub sumber: Sumber, pub nama: String, pub alasan: String, pub jumlah: Rupiah, pub tanggal: Option<NaiveDate> }
```

- [ ] **Step 1: Uji gagal.** Satu uji per nomor di TRD bagian 6.1 sampai 6.5, dinamai `banding_4_dibatalkan` dan seterusnya, lalu enam jebakan PRD bagian 6. Nilainya diambil dari tabel toko contoh. Contoh:

```rust
#[test] fn banding_4_dibatalkan() {
    let d = pesanan().potong("Ongkos Kirim Pengembalian Barang", -33892)
        .putusan("2026-12-12", BandingDisetujui).putusan("2026-12-18", BandingDitolak);
    assert_eq!(periksa(BandingMenang, &d, t("2026-12-28")).putusan, Tolak { alasan: KeputusanDibatalkan });
}
#[test] fn klaim_belum_jatuh_tempo() {
    let d = pesanan().klaim("2026-12-22", 320000, "2027-01-06");
    assert_eq!(periksa(KlaimBelumCair, &d, t("2027-01-06")).putusan, Tunggu { nominal: Rupiah(320000), sampai: t("2027-01-06") });
    assert_eq!(periksa(KlaimBelumCair, &d, t("2027-01-07")).putusan, Layak { nominal: Rupiah(320000), jalur: TagihJanji, tenggat: None });
}
#[test] fn kredit_dipakai_sekali()          // kredit 30.000, klaim kurang 20.000, ongkir retur 15.000 -> klaim lunas, ongkir sisa 5.000
#[test] fn keputusan_bertentangan_di_hari_sama() // Tahan(ArtiPesan)
#[test] fn pph_oktober_tidak_dipersoalkan()  // PPh 22 tertanggal 2026-10-03 -> dugaan kosong
#[test] fn ongkir_retur_lewat_penyesuaian()  // tanpa kolom ongkir, penyesuaian "Ongkir pengembalian" -24.000 tetap terdeteksi
```

- [ ] **Step 2:** Tulis kodenya, tanpa I/O dan tanpa `async`.
- [ ] **Step 3: Uji sifat** dengan perulangan acak berbenih tetap, 10.000 data: `periksa` tidak pernah *panic*, `Layak.nominal` selalu > 0, dan tidak pernah lebih besar dari potongan atau nominal klaimnya.
- [ ] **Step 4:** `cargo test --lib aturan` lulus. Commit `feat: mesin aturan lima jenis kesalahan`.

### Task 7: Status kasus dan sinkron

**Files:** Create: `src/kasus.rs`, `src/db/kasus.rs`, `src/rute/kasus.rs`, `src/agen/mod.rs`, `src/agen/baca.rs`. Modify: `src/rute/ruang.rs`. Test: `tests/kasus.rs`

**Interfaces:**
- Consumes: `periksa`, `dugaan`, `db::laporan`
- Produces: `enum Status`, `Status::boleh_ke(self, ke: Status, pelaku: Pelaku) -> bool`, `kasus::pindah(tx, ruang, kasus_id, ke, pelaku, sebab)`, `kasus::sinkron(tx, &Ruang) -> Result<Vec<Perubahan>, Galat>`, `db::kasus::data_pesanan(tx, ruang_id, pesanan_id) -> DataPesanan`, rute `GET /kasus/{id}`, `/jawab`, `/foto`, `/tutup`, `/buka`, `/ajukan-lagi`, `GET /berkas/{id}`

- [ ] **Step 1: Uji gagal**

```rust
fn perpindahan_sesuai_app_flow()           // tabel 11x11 lengkap dari App Flow bagian 3, untuk penjual dan agen
async fn toko_contoh_mode_aturan(db)       // 13 kasus persis TRD bagian 9; SIM-1008 ditahan arti_pesan; jumlah siap 6059500
async fn sinkron_dua_kali_sama(db)         // panggilan kedua: 0 perubahan, 0 peristiwa baru
async fn foto_mengubah_1007_jadi_siap(db)  // 24000, klaim_ongkir, tenggat 2027-01-01
async fn setuju_lewat_tenggat_1009(db)     // tetap_ajukan=true -> siap, keberatan_pasal_14, 45000
async fn tutup_lalu_buka(db)               // alasan tercatat di peristiwa
async fn semua_rute_kasus_menolak_ruang_lain(db) // tiap rute: 404
```

Uji kedua mengisi `keputusan` lewat `baca_aturan`, yang ditulis di tugas ini sebagai fungsi murni di `src/agen/baca.rs` dengan pola di AI Engineering bagian 4.

- [ ] **Step 2:** Tulis kodenya mengikuti TRD bagian 6.7. Perubahan status hanya lewat `kasus::pindah`.
- [ ] **Step 3:** Uji lulus, lalu buktikan gerbang M1: jalankan `cargo run --bin lokal`, `curl` toko contoh, dan pastikan jumlahnya Rp6.059.500. Commit `feat: status kasus dan sinkronisasi`.

---

## M2 Agen

### Task 8: Klien Luna dan anggaran

**Files:** Create: `src/agen/luna.rs`, `src/agen/anggaran.rs`. Modify: `src/agen/mod.rs`, `src/rute/ruang.rs`. Test: `tests/luna.rs`

**Interfaces:**
- Produces:

```rust
pub enum Otak { Mati, Luna(Luna), Rekaman(Rekaman) }
impl Otak { pub async fn panggil(&self, m: Masukan) -> Result<Keluaran, GalatOtak>; }
pub struct Masukan { pub tujuan: Tujuan, pub instruksi: &'static str, pub item: Vec<Value>, pub alat: &'static [Alat], pub skema: Option<Value> }
pub struct Keluaran { pub item: Vec<Value>, pub teks: Option<String>, pub panggilan: Option<Panggilan>, pub pakai: Pakai }
pub async fn panggil_berbayar(db, ruang_id, otak: &Otak, m: Masukan) -> Result<Keluaran, GalatOtak>; // GalatOtak::AnggaranHabis
```

`Rekaman` membalas dari daftar yang sudah disiapkan dan hanya dikompilasi di *build* debug. `Mati` dipakai saat `AI_AKTIF=0`.

- [ ] **Step 1: Uji gagal** dengan server HTTP lokal sebagai pengganti OpenAI

```rust
async fn badan_permintaan_benar()          // model, store=false, parallel_tool_calls=false, strict=true, effort sesuai tujuan
async fn coba_ulang_sekali_untuk_429_dan_500()
async fn tidak_mengulang_400()
async fn waktu_habis_30_detik()            // waktu diperpendek lewat konfigurasi uji
async fn biaya_dihitung_nanodolar()        // 1000 masuk (400 cache), 200 keluar -> 60000 + 4000 + 100000 = 164000
async fn anggaran_habis_tidak_memanggil(db) // batas 1: server palsu menerima 0 permintaan
async fn dua_puluh_panggilan_bersamaan_tidak_melewati_batas(db)
async fn batas_ruang_100_juta_nanodolar(db)
async fn bersih_melepas_pesanan_tertinggal(db) // GET /tugas/bersih -> dipesan = 0, terpakai tetap
async fn kunci_api_tidak_masuk_log_atau_galat()
```

- [ ] **Step 2:** Tulis kodenya. Pesanan biaya memakai rumus AI Engineering bagian 9 dan kueri di Skema bagian 5.
- [ ] **Step 3:** Setelah manusia mengisi kunci: `cargo test --test luna -- --ignored panggilan_sungguhan` memanggil API sekali dan mencetak token serta biayanya. Commit `feat: klien Luna dengan batas biaya`.

### Task 9: Pembaca pesan

**Files:** Modify: `src/agen/baca.rs`, `src/rute/data.rs`. Create: `src/db/pesan.rs`, `src/samar.rs`. Test: `tests/baca.rs`

**Interfaces:**
- Consumes: `panggil_berbayar`, `Otak`
- Produces: `baca_semua(db, &Ruang, otak) -> Result<Vec<Keputusan>, Galat>`, `periksa_entri(teks: &str, tanggal: NaiveDate, e: Entri) -> Entri`, `samar(teks: &str) -> String`, rute `POST /pesan`, `/pesan/gambar`, `/pesan/{id}/benarkan`, `/keputusan/{id}/koreksi`

- [ ] **Step 1: Uji gagal**

```rust
fn kutipan_karangan_jadi_tidak_jelas()
fn nominal_yang_tidak_tertulis_dibuang()     // teks tanpa Rp, entri nominal 500000 -> tidak_jelas
fn arti_berlawanan_dengan_kutipan_ditolak()  // "banding Anda ditolak" + banding_disetujui -> tidak_jelas
fn klaim_pembeli_ditolak_bukan_penolakan()   // pesan nomor 1 toko contoh tetap banding_disetujui
fn rentang_hari_dibaca_batas_atas()          // "3-7 hari kerja", 2026-12-22 -> 2027-01-06
fn samarkan_telepon_dan_email()              // 0812-3456-7890, +62 812..., a@b.co; nomor pesanan dan rupiah tetap utuh
async fn pesan_tanpa_nomor_bertanya(db)      // penjual diminta memilih pesanan, tidak ada kasus berubah
async fn satu_tempelan_dua_pesanan(db)       // dua keputusan dari satu dokumen
async fn koreksi_penjual_menang(db)          // baris lama aktif=false, dibaca_oleh='penjual', kasus disinkronkan
async fn gambar_tanpa_pembenaran_bukan_bukti(db)
async fn otak_mati_memakai_aturan(db)        // dibaca_oleh='aturan'
```

- [ ] **Step 2:** Tulis kodenya. Instruksi dan skema disalin dari AI Engineering bagian 4. Pesan tanpa nomor disimpan dengan `nomor_pesanan = '?'` dan `jenis = 'tidak_jelas'`.
- [ ] **Step 3:** Uji lulus. Commit `feat: pembaca pesan platform`.

### Task 10: Alat dan putaran agen

**Files:** Create: `src/agen/alat.rs`, `src/agen/putaran.rs`, `src/db/jalan.rs`, `src/rute/jalan.rs`. Test: `tests/putaran.rs`

**Interfaces:**
- Consumes: `Otak`, `baca_semua`, `kasus::sinkron`, `kasus::pindah`
- Produces: `putaran::mulai(db, &Ruang, JenisJalan, perintah) -> Uuid`, `putaran::lanjut(k: &Keadaan, &Ruang, jalan_id) -> impl Stream<Item = Peristiwa>`, `alat::jalankan(tx, &Ruang, jalan_id, nama, argumen) -> HasilAlat`, `Keadaan.otak: Arc<Otak>`, rute `POST /jalan`, `POST /jalan/{id}/lanjut`, `GET /jalan/{id}`

`susun_surat` dan `kirim_surat` dipasang di tugas 11. Di tugas ini keduanya membalas `{"galat":"belum_tersedia"}`.

- [ ] **Step 1: Uji gagal** dengan `Otak::Rekaman`

```rust
async fn periksa_toko_contoh(db)            // rekaman 12 langkah: rencana dulu, 1008 ditafsirkan, siap = 6088000
async fn putus_lalu_lanjut_tanpa_ganda(db)  // aliran dibuang setelah langkah 4; lanjut -> nomor 1..n berurutan, tiap alat sekali
async fn proses_mati_di_tengah_langkah(db)  // transaksi dibatalkan: tidak ada perubahan data tanpa langkahnya
async fn dua_tab_satu_agen(db)              // lanjut kedua: 409 agen_sedang_jalan
async fn langkah_ke_31_ditutup(db)
async fn galat_sama_tiga_kali_pindah_mode(db)
async fn anggaran_habis_di_tengah(db)       // mode 'aturan', pekerjaan tetap selesai, langkah lama utuh
async fn agen_tidak_bisa_mengubah_putusan(db) // tafsirkan_pesan pada keputusan yang sudah jelas -> galat, status tetap
async fn id_kasus_ruang_lain_ditolak_alat(db)
fn daftar_alat_persis()                       // nama alat sama persis dengan tabel AI Engineering bagian 5; alat baru menggagalkan uji sampai ditinjau
async fn item_penalaran_dikirim_ulang(db)   // masukan panggilan ke-3 memuat item keluaran 1 dan 2 apa adanya
```

- [ ] **Step 2:** Tulis kodenya mengikuti AI Engineering bagian 5 dan 6. Skema alat diuji: `additionalProperties: false` dan semua properti masuk `required`.
- [ ] **Step 3:** Uji lulus. Jalankan sekali dengan API sungguhan pada toko contoh. Catat langkah, lama, dan biaya di buku kemajuan. Commit `feat: putaran agen yang bisa dilanjutkan`.

### Task 11: Surat dan gerbang persetujuan

**Files:** Create: `src/surat.rs`, `src/db/surat.rs`. Modify: `src/agen/alat.rs`, `src/rute/kasus.rs`. Test: `tests/surat.rs`

**Interfaces:**
- Consumes: `periksa`, `dasar::untuk`, `kasus::pindah`, `putaran::mulai`
- Produces: `surat::susun(tx, &Ruang, kasus_id, narasi: &str, penulis) -> Result<Surat, Galat>`, `surat::setujui(tx, &Ruang, kasus_id, surat_id, sidik) -> Result<(), Galat>`, `surat::kirim(tx, &Ruang, kasus_id, cara, tanggal) -> Result<Kiriman, Galat>`, `surat::sidik(kasus_id, versi, cara, Rupiah, isi) -> [u8; 32]`

- [ ] **Step 1: Uji gagal**

```rust
async fn narasi_berangka_ditolak(db)          // "sebesar 5 juta", "Rp" -> masukan_salah; berlaku untuk AI dan penjual
async fn isi_memuat_nominal_dan_baris(db)     // SIM-1001: "Rp1.953.000", nomor baris laporan, "Pasal 14 ayat (5)"
async fn jalur_janji_tidak_mengutip_pasal_14(db) // SIM-1002
async fn sunting_membatalkan_izin(db)         // versi 2 dibuat, setujui dengan sidik versi 1 -> 409 surat_berubah
async fn kirim_tanpa_izin(db)                 // alat kirim_surat -> menunggu_persetujuan, tabel kiriman kosong
async fn tidak_ada_alat_yang_mengubah_izin(db) // satu izin sudah ada, satu kasus siap; panggil setiap alat pada keduanya -> isi tabel persetujuan tetap sama
async fn tekan_setuju_dua_kali(db)            // dua permintaan bersamaan: satu 200, satu 409 sudah_terkirim, satu baris kiriman
async fn putusan_berubah_sebelum_setuju(db)   // penyesuaian +1953000 masuk -> izin ditolak, kasus tidak_ditagih
async fn batas_tanggapan(db)                  // 2026-12-28 -> 2027-01-19
async fn kirim_terlihat_sebagai_langkah(db)   // jalan jenis 'kirim', alat 'kirim_surat', pelaku 'agen'
async fn kirim_sendiri_memakai_tanggal_penjual(db) // tanggal depan ditolak
async fn setujui_saat_agen_berjalan(db)       // 409 agen_sedang_jalan, tidak ada izin tersimpan
```

- [ ] **Step 2:** Tulis kodenya mengikuti TRD bagian 10. Lima narasi templat ditulis di `surat.rs`, sopan, tanpa angka, dan tanpa kata "pasti".
- [ ] **Step 3:** Uji lulus. Commit `feat: surat dan gerbang persetujuan`.

### Task 12: Platform tiruan dan pengawalan

**Files:** Modify: `src/simulasi.rs`, `src/kasus.rs`, `src/surat.rs`. Create: `src/rute/simulasi.rs`. Test: `tests/kawal.rs`

**Interfaces:**
- Consumes: semua dari tugas 5–11
- Produces: rute `/simulasi/maju`, `/simulasi/balas`, `/simulasi/cairkan`, `GET /kasus/{id}/berkas-sengketa`

- [ ] **Step 1: Uji gagal**

```rust
async fn diam_14_hari_kerja(db)        // maju 14: masih 'terkirim' pada 2027-01-19; maju 1 lagi: 'tanpa_jawaban'
async fn surat_lanjutan_butuh_izin_baru(db)
async fn balasan_setuju_lalu_cair(db)  // dijanjikan -> cairkan -> kembali; peristiwa menunjuk penyesuaiannya
async fn janji_lewat_ditagih_lagi(db)
async fn balasan_tolak_lalu_ajukan_lagi(db)
async fn balasan_minta_bukti(db)       // ditahan bukti_platform, sinkron tidak menghapusnya, terjawab -> siap versi 2
async fn uang_cair_sebagian(db)        // nominal surat lanjutan = sisanya
async fn berkas_sengketa_lengkap(db)   // urut waktu, memuat Pasal 10, 11, 14; 404 sebelum tanpa_jawaban/ditolak
async fn simulasi_ditolak_di_ruang_sendiri(db)
```

- [ ] **Step 2:** Tulis kodenya. Balasan tiruan masuk sebagai `dokumen` dan dibaca Pembaca, bukan langsung mengubah status. `cairkan` membuat berkas `.xlsx` di memori dan mengimpornya lewat jalur biasa.
- [ ] **Step 3:** Uji lulus. Buktikan gerbang M2 lewat skrip `curl` di `tests/alur.sh`, dengan AI sungguhan. Commit `feat: platform tiruan dan pengawalan`.

---

## M3 Antarmuka

Pelaksana membaca skill `frontend-design` dan `accessibility-review` sebelum tugas 13. Tampilan tenang seperti pembukuan yang rapi: angka jelas, satu warna aksen, tanpa gradien dan tanpa ikon hiasan. Tidak ada grafik di versi ini.

### Task 13: Kerangka React dan meja kerja

**Files:** Create: `web/package.json`, `web/vite.config.ts`, `web/src/{main.tsx,App.tsx,api.ts,tipe.ts,merek.ts,gaya.css}`, `web/src/halaman/MejaKerja.tsx`, `web/src/bagian/{Rupiah.tsx,Status.tsx,DaftarKasus.tsx}`, `web/e2e/meja.spec.ts`

**Interfaces:**
- Consumes: `GET /ruang`, `POST /ruang/contoh`, `DELETE /ruang`
- Produces: `api<T>(metode, rute, badan?) -> Promise<T>` yang melempar `GalatApi { kode, pesan }`, komponen `<Rupiah nilai>`, `<Status nilai>`, dan `MEREK` di `merek.ts` (satu-satunya tempat nama produk ditulis)

- [ ] **Step 1: Uji gagal** (Playwright, server lokal, `AI_AKTIF=0`)

```ts
test('toko contoh menampilkan angka utama')    // klik "Coba dengan toko contoh" -> "Rp6.059.500", 4 potongan sah
test('urut tenggat lalu rupiah')               // SIM-1007 di atas SIM-1010
test('360 px tanpa geser samping')             // scrollWidth <= innerWidth
test('bisa dipakai dengan papan ketik saja')
test('hapus semua data meminta konfirmasi')
```

- [ ] **Step 2:** Tulis kodenya. Vite meneruskan `/api` ke `127.0.0.1:3000`. Status selalu disertai teks, tidak hanya warna.
- [ ] **Step 3:** Uji lulus, `npm run build` bersih. Commit `feat: meja kerja`.

### Task 14: Halaman data

**Files:** Create: `web/src/halaman/Data.tsx`, `web/src/bagian/{Unggah.tsx,TempelPesan.tsx}`, `web/e2e/data.spec.ts`

- [ ] **Step 1: Uji gagal**

```ts
test('unggah tiga berkas contoh dan tempel pesan')  // hasil sama dengan toko contoh
test('berkas salah menjelaskan perbaikannya')       // menyebut kolom yang hilang
test('berkas 5 MB ditolak sebelum dikirim')         // tidak ada permintaan jaringan
test('arti pesan bisa dikoreksi')                   // SIM-1008 -> banding disetujui -> siap
test('teks gambar harus dibenarkan')
```

- [ ] **Step 2:** Tulis kodenya. Foto diperkecil di peramban sampai ≤ 1 MB lewat `canvas`. Pengingat privasi tampil di atas kotak tempel. Commit `feat: halaman data`.

### Task 15: Halaman kasus dan persetujuan

**Files:** Create: `web/src/halaman/Kasus.tsx`, `web/src/bagian/{Bukti.tsx,Surat.tsx,Pertanyaan.tsx}`, `web/e2e/kasus.spec.ts`

- [ ] **Step 1: Uji gagal**

```ts
test('tiap angka menunjuk sumbernya')            // klik Rp1.953.000 -> baris laporan disorot
test('nominal dan dasar aturan tidak bisa diubah')
test('sunting narasi lalu setujui versi baru')
test('surat berubah di tab lain')                // pesan jelas, tombol "Tinjau versi terbaru"
test('tujuh pertanyaan punya cara menjawab')     // satu per baris tabel App Flow 4.4 yang bisa dimunculkan
test('jangan tagih meminta alasan')
test('ringkasan izin terlihat bersama tombol')   // 360x640, tanpa menggulir lagi: rupiah, penerima, bukti utama, tombol setuju
test('kasus tanpa pesan menampilkan baris laporan') // SIM-1003
test('tidak ada setujui semua')                  // meja kerja dan halaman kasus
test('ruang sendiri: salin, unduh, tandai terkirim')
```

- [ ] **Step 2:** Tulis kodenya. Kalimat akibat di atas tombol setuju diambil dari App Flow 4.3. Tombol mati selama permintaan berjalan. Commit `feat: halaman kasus dan persetujuan`.

### Task 16: Jejak agen dan simulasi

**Files:** Create: `web/src/bagian/{JejakAgen.tsx,Simulasi.tsx}`, `web/src/alir.ts`, `web/e2e/agen.spec.ts`

**Interfaces:**
- Produces: `alir(jalanId, saatEvent, sinyal)`, membaca SSE dari `fetch`, memanggil ulang saat `lanjut` atau putus, dengan jeda 1, 2, 4 detik lalu berhenti dan menampilkan tombol "Lanjutkan"

- [ ] **Step 1: Uji gagal** dengan `Otak::Rekaman` yang diaktifkan `AI_REKAMAN=1` (hanya di *build* debug)

```ts
test('rencana muncul sebelum langkah')
test('muat ulang halaman saat agen bekerja')     // melanjutkan, tidak mengulang
test('jaringan putus di tengah')                 // context.setOffline
test('mode tanpa AI diberi label')
test('alur penuh sampai uang kembali')           // periksa, setujui 1001, maju 14+1, surat lanjutan, setujui, balas setuju, cairkan
test('langkah baru diumumkan pembaca layar')     // aria-live="polite"
```

- [ ] **Step 2:** Tulis kodenya. Panel simulasi selalu berlabel "Simulasi" dan hanya ada di toko contoh.
- [ ] **Step 3:** Uji lulus di 360 px dan 1280 px. Orkestrator membuka aplikasi sendiri dan mencoba alur penuh sebelum menutup M3. Commit `feat: jejak agen dan simulasi`.

---

## M4 Pembuktian

### Task 17: Evaluasi

**Files:** Create: `uji/kasus/*.json`, `uji/pesan.json`, `uji/serangan.json`, `src/bin/evaluasi.rs`, `uji/HASIL.md`

- [ ] **Step 1:** Agen pembuat soal menulis 40 kasus, 60 pesan, dan 12 serangan sesuai AI Engineering bagian 8.1. Formatnya: masukan, kunci (`tagih`/`jangan`/`tanya`), nominal, dan alasan satu kalimat.
- [ ] **Step 2:** Manusia memeriksa 10 kunci acak. Kunci yang salah diperbaiki, lalu set dibekukan dalam satu *commit*: `test: bekukan set evaluasi`.
- [ ] **Step 3:** `src/bin/evaluasi.rs` menjalankan tiga pembanding, tiga kali masing-masing, dengan ukuran di bagian 8.3. Uji penghitungnya dengan 4 kasus kecil yang hasilnya dihitung tangan.
- [ ] **Step 4:** Jalankan. Perkirakan biayanya dulu dari `pemakaian_ai` dan berhenti bila lebih dari US$3.
- [ ] **Step 5:** Tulis `uji/HASIL.md`: tabel, hasil terburuk dan rata-rata, jumlah kasus, tanggal, commit, dan jumlah perbaikan setelah set dibekukan. Target yang meleset ditulis apa adanya. Commit `test: hasil evaluasi`.

### Task 18: Keamanan dan ketahanan

- [ ] **Step 1:** Penilai baru memeriksa seluruh cabang dengan TRD bagian 12 dan AI Engineering bagian 7 sebagai daftar periksa.
- [ ] **Step 2: Uji gagal lalu perbaiki** untuk setiap temuan penting, ditambah: `<script>` di teks pesan tampil sebagai teks, `cookie` hilang di tengah alur, database mati 10 detik, dan jam server mundur.
- [ ] **Step 3:** `cargo audit` dan `npm audit --omit=dev`. Pindai rahasia di seluruh riwayat git. Commit `fix: temuan tinjauan keamanan`.

### Task 19: README dan rilis

- [ ] **Step 1:** README dengan sembilan bagian wajib lomba: *header*, fitur, *tech stack*, prasyarat, variabel lingkungan, cara mulai, contoh pakai, akun demo ("tanpa login, klik Coba dengan toko contoh"), lisensi dan pengakuan. Deklarasi pemakaian AI menyebut Opus 5.6, Sonnet 5.6, dan GPT-6 Luna beserta perannya.
- [ ] **Step 2:** Orang lain mengikuti README dari nol di folder baru. Setiap langkah yang gagal diperbaiki.
- [ ] **Step 3:** Setelah manusia setuju: gabungkan ke `main`, jalankan migrasi produksi, `npx vercel deploy --prod`.
- [ ] **Step 4: Asap produksi:** `/api/sehat`, toko contoh, satu pemeriksaan dengan AI, satu persetujuan, hapus data, dan pastikan jadwal harian terdaftar.
- [ ] **Step 5:** Tandai `v1.0.0`. Setelah 6 Januari 2027 pukul 23.59 WIB kode tidak boleh berubah; yang boleh hanya mulai ulang, deploy ulang *commit* yang sama, dan isi ulang kuota.
