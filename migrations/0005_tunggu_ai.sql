-- Berapa kali berturut-turut jalan ini menunggu kuota AI per menit.
ALTER TABLE jalan ADD COLUMN tunggu smallint NOT NULL DEFAULT 0;
