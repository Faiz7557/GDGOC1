-- Server menolak memanggil AI lagi sebelum jeda kuotanya lewat.
ALTER TABLE jalan ADD COLUMN tunggu_sampai timestamptz;
