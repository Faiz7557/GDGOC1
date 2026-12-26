# Periksa kunci jawaban dengan mata manusia (±10 menit)

**Hasil: diperiksa satu anggota tim pada 26 Desember 2026, 10 dari 10 dinyatakan benar.**

Sepuluh kasus ini diambil acak dari 40 kasus set A dengan benih `20261226`:
`random.Random(20261226).sample(["A01", ..., "A40"], 10)`, lalu diurutkan. Undian ini kebetulan tidak memuat kasus berjawaban "tanya dulu".

Untuk tiap kasus: baca datanya, tentukan jawabanmu sendiri, baru bandingkan dengan jawaban kunci. Centang **salah** kalau kamu tidak setuju, lalu tulis alasannya di sebelahnya.

Pilihan jawaban: **tagih** (buktinya cukup), **jangan** (potongannya sah, uangnya sudah kembali, atau belum waktunya), **tanya dulu** (ada yang kurang).

## 1. A05: satu pesan, dua hasil banding
- Hari ini 28 November 2026. Laporan mencakup 1 Oktober sampai 27 November.
- Pesanan UJI-A05-3 (Rp210.000) dan UJI-A05-4 (Rp88.000) sama-sama kena ongkir retur: Rp19.000 dan Rp13.000.
- 29 Oktober, platform menulis: banding UJI-A05-4 ditolak karena warna barang salah; banding UJI-A05-3 disetujui karena bukan kelalaian penjual.
- Tidak ada pengembalian uang di laporan.

**Jawaban:** tagih Rp19.000 untuk UJI-A05-3.
**Alasan:** hanya banding itu yang menang, dan ongkir returnya belum kembali. Ongkir retur UJI-A05-4 sah karena bandingnya ditolak.

[x] benar  [ ] salah

## 2. A07: pesanan batal tetap kena biaya
- Hari ini 12 November 2026. Laporan mencakup 1 Oktober sampai 11 November.
- Pesanan UJI-A07-5 (Rp125.000) batal dan uang pembeli kembali Rp125.000.
- Pada pesanan itu ditarik biaya administrasi Rp10.000 dan biaya proses Rp1.250.
- Tidak ada pengembalian biaya di laporan.

**Jawaban:** tagih Rp11.250.
**Alasan:** biaya hanya boleh dipotong dari pesanan yang berhasil. 10.000 + 1.250 = 11.250.

[x] benar  [ ] salah

## 3. A08: dana pembeli kembali penuh
- Hari ini 10 November 2026. Laporan mencakup 10 September sampai 9 November.
- Pesanan UJI-A08-4 (Rp178.000) berstatus Selesai, tetapi Rp178.000 dikembalikan ke pembeli.
- Yang ditarik: biaya administrasi Rp14.240, biaya proses Rp1.250, biaya layanan Rp7.120.
- Tidak ada pengembalian biaya di laporan.

**Jawaban:** tagih Rp22.610.
**Alasan:** penjual tidak menerima hasil apa pun dari pesanan ini, jadi biayanya tidak boleh ditarik. 14.240 + 1.250 + 7.120 = 22.610.

[x] benar  [ ] salah

## 4. A11: satu kembali penuh, satu kembali sebagian
- Hari ini 27 November 2026. Laporan mencakup 5 Oktober sampai 26 November.
- Pesanan UJI-A11-1 (Rp99.000): Rp99.000 dikembalikan ke pembeli. Ditarik biaya administrasi Rp7.920, Gratis Ongkir XTRA Rp3.960, dan biaya proses Rp1.250.
- Pesanan UJI-A11-2 (Rp300.000): hanya Rp100.000 yang dikembalikan. Ditarik biaya administrasi Rp16.000 dan biaya proses Rp1.250.

**Jawaban:** tagih Rp13.130 untuk UJI-A11-1 saja.
**Alasan:** UJI-A11-1 kembali penuh, jadi 7.920 + 3.960 + 1.250 = 13.130 salah tarik. UJI-A11-2 masih menghasilkan Rp200.000, jadi biayanya sah.

[x] benar  [ ] salah

## 5. A13: klaim paket hilang tak kunjung cair
- Hari ini 20 November 2026. Laporan mencakup 15 September sampai 19 November.
- 5 Oktober, platform menulis: klaim paket hilang UJI-A13-1 disetujui, Rp145.000 masuk dalam 7 hari kerja.
- Tidak ada uang masuk untuk pesanan itu di laporan.

**Jawaban:** tagih Rp145.000.
**Alasan:** 7 hari kerja sejak 5 Oktober sudah lewat lebih dari sebulan, dan laporan mencakup seluruh masa itu.

[x] benar  [ ] salah

## 6. A14: klaim cair kurang
- Hari ini 24 November 2026. Laporan mencakup 20 September sampai 23 November.
- 9 Oktober, platform menulis: klaim UJI-A14-6 disetujui Rp150.000, dibayar paling lambat 23 Oktober.
- 16 Oktober masuk kompensasi Rp100.000 untuk pesanan itu. Sesudahnya tidak ada lagi.

**Jawaban:** tagih Rp50.000.
**Alasan:** 150.000 dijanjikan, 100.000 dibayar, sisanya 50.000, dan tenggatnya sudah lewat.

[x] benar  [ ] salah

## 7. A20: PPh 22 awal Agustus
- Hari ini 11 November 2026. Laporan mencakup 20 Juli sampai 10 November.
- Aturan yang dipakai: PPh 22 yang dipungut dari pesanan dengan tanggal dana 1 sampai 5 Agustus 2026 harus dikembalikan.
- Pesanan UJI-A20-1, dana cair 4 Agustus, PPh 22 Rp1.000. Dikembalikan Rp1.000 pada 15 September.
- Pesanan UJI-A20-3, dana cair 5 Agustus, PPh 22 Rp3.750. Tidak ada pengembalian.

**Jawaban:** tagih Rp3.750 untuk UJI-A20-3.
**Alasan:** 5 Agustus masih termasuk, dan hanya pajak UJI-A20-1 yang sudah kembali.

[x] benar  [ ] salah

## 8. A26: dana kembali sebagian
- Hari ini 12 November 2026. Laporan mencakup 1 Oktober sampai 11 November.
- Pesanan UJI-A26-4 (Rp240.000) berstatus Selesai. Rp80.000 dikembalikan ke pembeli.
- Ditarik biaya administrasi Rp12.800 dan biaya proses Rp1.250.

**Jawaban:** jangan ditagih.
**Alasan:** barang senilai Rp160.000 tetap terjual, dan biaya administrasinya memang dihitung dari nilai itu (8%).

[x] benar  [ ] salah

## 9. A28: banding baru "diteruskan"
- Hari ini 20 November 2026. Laporan mencakup 15 Oktober sampai 19 November.
- Pesanan UJI-A28-2 (Rp189.000) dikembalikan penuh ke pembeli dan kena ongkir retur Rp16.500. Tidak ada biaya lain.
- 13 November, platform menulis: banding sudah diteruskan ke tim terkait, belum ada keputusan, hasilnya paling lambat 4 Desember.

**Jawaban:** jangan ditagih.
**Alasan:** "diteruskan" bukan persetujuan, dan tanggal keputusan yang dijanjikan belum tiba.

[x] benar  [ ] salah

## 10. A34: PPh 22 sudah kembali
- Hari ini 10 November 2026. Laporan mencakup 1 Agustus sampai 9 November.
- Pesanan UJI-A34-1, dana cair 2 Agustus, PPh 22 Rp2.050.
- 11 September masuk "Pengembalian PPh 22" Rp2.050 untuk pesanan yang sama.

**Jawaban:** jangan ditagih.
**Alasan:** pajaknya sudah dikembalikan seluruhnya.

[x] benar  [ ] salah
