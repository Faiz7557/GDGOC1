-- Supaya pembersihan harian tidak melepas pesanan milik panggilan yang sedang berjalan.
ALTER TABLE anggaran_ai ADD COLUMN dipesan_terakhir timestamptz NOT NULL DEFAULT '-infinity';
