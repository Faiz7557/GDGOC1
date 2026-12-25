-- Angka hasil baca tiap berkas; tidak bisa dihitung ulang dari baris yang tersimpan.
ALTER TABLE laporan
  ADD COLUMN jumlah_pesanan integer NOT NULL DEFAULT 0,
  ADD COLUMN dilewati integer NOT NULL DEFAULT 0;
