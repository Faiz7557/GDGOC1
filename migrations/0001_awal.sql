CREATE TABLE ruang (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  sidik_token   bytea NOT NULL UNIQUE CHECK (octet_length(sidik_token) = 32),
  mode          text NOT NULL DEFAULT 'kosong' CHECK (mode IN ('kosong','contoh','sendiri')),
  hari_simulasi date,
  ai_nusd       bigint NOT NULL DEFAULT 0 CHECK (ai_nusd >= 0),
  dibuat        timestamptz NOT NULL DEFAULT now(),
  kedaluwarsa   timestamptz NOT NULL DEFAULT now() + interval '24 hours'
);
CREATE INDEX ruang_kedaluwarsa_idx ON ruang (kedaluwarsa);

CREATE TABLE laporan (
  id        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id  uuid NOT NULL REFERENCES ruang ON DELETE CASCADE,
  jenis     text NOT NULL CHECK (jenis IN ('penghasilan','pesanan')),
  nama      text NOT NULL,
  sidik     bytea NOT NULL CHECK (octet_length(sidik) = 32),
  dari      date,
  sampai    date,
  peringatan jsonb NOT NULL DEFAULT '[]',
  dibuat    timestamptz NOT NULL DEFAULT now(),
  UNIQUE (ruang_id, sidik),
  UNIQUE (ruang_id, id),
  CHECK (dari IS NULL OR sampai IS NULL OR dari <= sampai)
);

CREATE TABLE pesanan (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id     uuid NOT NULL REFERENCES ruang ON DELETE CASCADE,
  nomor        text NOT NULL CHECK (nomor ~ '^[A-Za-z0-9-]{4,40}$'),
  status       text,
  dibuat_pada  date,
  total_cocok  boolean NOT NULL DEFAULT true,
  UNIQUE (ruang_id, nomor),
  UNIQUE (ruang_id, id)
);

CREATE TABLE komponen (
  id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  ruang_id      uuid NOT NULL,
  laporan_id    uuid NOT NULL,
  pesanan_id    uuid NOT NULL,
  nama          text NOT NULL,
  jumlah        bigint NOT NULL CHECK (jumlah <> 0),
  dilepas_pada  date,
  no_pengajuan  text NOT NULL DEFAULT '',
  sheet         text NOT NULL,
  baris         integer NOT NULL CHECK (baris > 0),
  FOREIGN KEY (ruang_id, laporan_id) REFERENCES laporan (ruang_id, id) ON DELETE CASCADE,
  FOREIGN KEY (ruang_id, pesanan_id) REFERENCES pesanan (ruang_id, id) ON DELETE CASCADE,
  UNIQUE (ruang_id, id),
  -- Laporan mingguan dan bulanan bisa tumpang tindih; baris yang sama tidak boleh dihitung dua kali.
  UNIQUE NULLS NOT DISTINCT (pesanan_id, dilepas_pada, no_pengajuan, nama)
);
CREATE INDEX komponen_laporan_idx ON komponen (ruang_id, laporan_id);
CREATE INDEX komponen_nama_idx ON komponen (ruang_id, nama);

CREATE TABLE penyesuaian (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  ruang_id    uuid NOT NULL,
  laporan_id  uuid NOT NULL,
  nomor_pesanan text,
  tanggal     date,
  tipe        text NOT NULL,
  alasan      text NOT NULL DEFAULT '',
  jumlah      bigint NOT NULL CHECK (jumlah <> 0),
  urutan      smallint NOT NULL DEFAULT 1,
  baris       integer NOT NULL CHECK (baris > 0),
  FOREIGN KEY (ruang_id, laporan_id) REFERENCES laporan (ruang_id, id) ON DELETE CASCADE,
  UNIQUE (ruang_id, id),
  -- urutan membedakan dua baris yang isinya memang sama dalam satu berkas.
  UNIQUE NULLS NOT DISTINCT (ruang_id, nomor_pesanan, tanggal, tipe, alasan, jumlah, urutan)
);
CREATE INDEX penyesuaian_laporan_idx ON penyesuaian (ruang_id, laporan_id);

CREATE TABLE selisih_ongkir (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  ruang_id    uuid NOT NULL,
  laporan_id  uuid NOT NULL,
  pesanan_id  uuid NOT NULL,
  estimasi    bigint NOT NULL CHECK (estimasi >= 0),
  aktual      bigint NOT NULL CHECK (aktual >= 0),
  alasan      text NOT NULL DEFAULT '',
  baris       integer NOT NULL CHECK (baris > 0),
  FOREIGN KEY (ruang_id, laporan_id) REFERENCES laporan (ruang_id, id) ON DELETE CASCADE,
  FOREIGN KEY (ruang_id, pesanan_id) REFERENCES pesanan (ruang_id, id) ON DELETE CASCADE,
  UNIQUE (ruang_id, id),
  UNIQUE (pesanan_id)
);
CREATE INDEX selisih_laporan_idx ON selisih_ongkir (ruang_id, laporan_id);

CREATE TABLE dokumen (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id    uuid NOT NULL REFERENCES ruang ON DELETE CASCADE,
  asal        text NOT NULL CHECK (asal IN ('tempel','gambar','platform_tiruan','contoh')),
  teks        text NOT NULL CHECK (length(teks) BETWEEN 1 AND 20000),
  tanggal     date NOT NULL,
  dibenarkan  boolean NOT NULL DEFAULT true,
  dibaca_pada timestamptz,
  dibuat      timestamptz NOT NULL DEFAULT now(),
  UNIQUE (ruang_id, id)
);

CREATE TABLE keputusan (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id      uuid NOT NULL,
  dokumen_id    uuid NOT NULL,
  nomor_pesanan text NOT NULL,
  jenis         text NOT NULL CHECK (jenis IN (
                  'banding_disetujui','banding_ditolak','klaim_disetujui','klaim_ditolak',
                  'keberatan_disetujui','keberatan_ditolak','minta_bukti','bukan_keputusan','tidak_jelas')),
  tanggal       date NOT NULL,
  nominal       bigint CHECK (nominal > 0),
  janji_sampai  date,
  kutipan       text NOT NULL,
  dibaca_oleh   text NOT NULL CHECK (dibaca_oleh IN ('ai','aturan','penjual')),
  aktif         boolean NOT NULL DEFAULT true,
  dibuat        timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (ruang_id, dokumen_id) REFERENCES dokumen (ruang_id, id) ON DELETE CASCADE,
  UNIQUE (ruang_id, id)
);
CREATE INDEX keputusan_pesanan_idx ON keputusan (ruang_id, nomor_pesanan) WHERE aktif;
CREATE UNIQUE INDEX keputusan_aktif_idx ON keputusan (dokumen_id, nomor_pesanan) WHERE aktif;

CREATE TABLE berkas (
  id        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id  uuid NOT NULL REFERENCES ruang ON DELETE CASCADE,
  jenis     text NOT NULL CHECK (jenis IN ('foto_timbangan','lainnya')),
  mime      text NOT NULL CHECK (mime IN ('image/jpeg','image/png','image/webp')),
  isi       bytea NOT NULL CHECK (octet_length(isi) BETWEEN 1 AND 1048576),
  dibuat    timestamptz NOT NULL DEFAULT now(),
  UNIQUE (ruang_id, id)
);

CREATE TABLE kasus (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id     uuid NOT NULL REFERENCES ruang ON DELETE CASCADE,
  pesanan_id   uuid,
  jenis        text NOT NULL CHECK (jenis IN (
                 'banding_menang','pesanan_gagal','klaim_belum_cair','pph_agustus','selisih_ongkir')),
  status       text NOT NULL CHECK (status IN (
                 'ditahan','menunggu','tidak_ditagih','siap','disetujui','terkirim',
                 'tanpa_jawaban','dijanjikan','ditolak_platform','kembali','ditutup')),
  nominal      bigint CHECK (nominal >= 0),
  jalur        text CHECK (jalur IN ('keberatan_pasal_14','tagih_janji','klaim_ongkir')),
  butuh        text CHECK (butuh IN ('keputusan','arti_pesan','nominal','foto_timbangan',
                 'laporan_agustus_september','pilihan_lewat_tenggat','cek_laporan','bukti_platform')),
  alasan       text CHECK (alasan IN ('sudah_dikembalikan','banding_kalah','keputusan_dibatalkan',
                 'pengembalian_sebagian','pesanan_berhasil','tidak_ada_potongan')),
  tenggat      date,
  janji_sampai date,
  jawaban      jsonb NOT NULL DEFAULT '{}',
  catatan      text NOT NULL DEFAULT '',
  dibuat       timestamptz NOT NULL DEFAULT now(),
  diubah       timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (ruang_id, pesanan_id) REFERENCES pesanan (ruang_id, id) ON DELETE CASCADE,
  UNIQUE (ruang_id, id),
  UNIQUE NULLS NOT DISTINCT (ruang_id, jenis, pesanan_id),
  CHECK ((jenis = 'pph_agustus') = (pesanan_id IS NULL)),
  CHECK (status <> 'ditahan' OR butuh IS NOT NULL),
  CHECK (status <> 'tidak_ditagih' OR alasan IS NOT NULL),
  CHECK (status <> 'menunggu' OR janji_sampai IS NOT NULL),
  CHECK (status NOT IN ('siap','disetujui','terkirim') OR (nominal > 0 AND jalur IS NOT NULL))
);
CREATE INDEX kasus_status_idx ON kasus (ruang_id, status);

CREATE TABLE bukti (
  id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  ruang_id       uuid NOT NULL,
  kasus_id       uuid NOT NULL,
  komponen_id    bigint,
  penyesuaian_id bigint,
  selisih_id     bigint,
  keputusan_id   uuid,
  berkas_id      uuid,
  aturan         text,
  FOREIGN KEY (ruang_id, kasus_id) REFERENCES kasus (ruang_id, id) ON DELETE CASCADE,
  FOREIGN KEY (ruang_id, komponen_id) REFERENCES komponen (ruang_id, id) ON DELETE CASCADE,
  FOREIGN KEY (ruang_id, penyesuaian_id) REFERENCES penyesuaian (ruang_id, id) ON DELETE CASCADE,
  FOREIGN KEY (ruang_id, selisih_id) REFERENCES selisih_ongkir (ruang_id, id) ON DELETE CASCADE,
  FOREIGN KEY (ruang_id, keputusan_id) REFERENCES keputusan (ruang_id, id) ON DELETE CASCADE,
  FOREIGN KEY (ruang_id, berkas_id) REFERENCES berkas (ruang_id, id) ON DELETE CASCADE,
  CHECK (num_nonnulls(komponen_id, penyesuaian_id, selisih_id, keputusan_id, berkas_id, aturan) = 1),
  UNIQUE NULLS NOT DISTINCT (kasus_id, komponen_id, penyesuaian_id, selisih_id, keputusan_id, berkas_id, aturan)
);

CREATE TABLE surat (
  id        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id  uuid NOT NULL,
  kasus_id  uuid NOT NULL,
  versi     smallint NOT NULL CHECK (versi > 0),
  jenis     text NOT NULL CHECK (jenis IN ('pertama','lanjutan')),
  narasi    text NOT NULL CHECK (length(narasi) BETWEEN 1 AND 4000),
  isi       text NOT NULL,
  nominal   bigint NOT NULL CHECK (nominal > 0),
  sidik     bytea NOT NULL CHECK (octet_length(sidik) = 32),
  ditulis_oleh text NOT NULL CHECK (ditulis_oleh IN ('ai','templat','penjual')),
  dibuat    timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (ruang_id, kasus_id) REFERENCES kasus (ruang_id, id) ON DELETE CASCADE,
  UNIQUE (kasus_id, versi),
  UNIQUE (ruang_id, id, sidik)
);

CREATE TABLE persetujuan (
  id        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id  uuid NOT NULL,
  surat_id  uuid NOT NULL UNIQUE,
  sidik     bytea NOT NULL,
  dibuat    timestamptz NOT NULL DEFAULT now(),
  -- Izin menunjuk ke sidik isi, jadi izin untuk isi lain ditolak database.
  FOREIGN KEY (ruang_id, surat_id, sidik) REFERENCES surat (ruang_id, id, sidik) ON DELETE CASCADE,
  UNIQUE (ruang_id, id, surat_id)
);

CREATE TABLE kiriman (
  id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id        uuid NOT NULL REFERENCES ruang ON DELETE CASCADE,
  surat_id        uuid NOT NULL UNIQUE,
  persetujuan_id  uuid NOT NULL,
  cara            text NOT NULL CHECK (cara IN ('platform_tiruan','sendiri')),
  tanggal         date NOT NULL,
  batas_tanggapan date NOT NULL,
  dibuat          timestamptz NOT NULL DEFAULT now(),
  -- Tanpa CASCADE: izin yang sudah dipakai tidak bisa dicabut.
  FOREIGN KEY (ruang_id, persetujuan_id, surat_id) REFERENCES persetujuan (ruang_id, id, surat_id),
  CHECK (batas_tanggapan > tanggal)
);

CREATE TABLE peristiwa (
  id        bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  ruang_id  uuid NOT NULL,
  kasus_id  uuid NOT NULL,
  dari      text,
  ke        text NOT NULL,
  pelaku    text NOT NULL CHECK (pelaku IN ('agen','penjual','sistem')),
  sebab     text NOT NULL DEFAULT '',
  dibuat    timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (ruang_id, kasus_id) REFERENCES kasus (ruang_id, id) ON DELETE CASCADE
);
CREATE INDEX peristiwa_kasus_idx ON peristiwa (ruang_id, kasus_id, id);

CREATE TABLE jalan (
  id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ruang_id      uuid NOT NULL REFERENCES ruang ON DELETE CASCADE,
  jenis         text NOT NULL CHECK (jenis IN ('periksa','kawal','kirim')),
  perintah      text NOT NULL CHECK (length(perintah) BETWEEN 1 AND 500),
  mode          text NOT NULL DEFAULT 'ai' CHECK (mode IN ('ai','aturan')),
  rencana       jsonb NOT NULL DEFAULT '[]',
  status        text NOT NULL DEFAULT 'jalan' CHECK (status IN ('jalan','selesai','gagal')),
  dikunci_sampai timestamptz,
  dibuat        timestamptz NOT NULL DEFAULT now(),
  UNIQUE (ruang_id, id)
);
CREATE UNIQUE INDEX jalan_aktif_idx ON jalan (ruang_id) WHERE status = 'jalan';

CREATE TABLE langkah (
  id        bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  ruang_id  uuid NOT NULL,
  jalan_id  uuid NOT NULL,
  nomor     smallint NOT NULL CHECK (nomor > 0),
  alat      text,
  judul     text NOT NULL,
  hasil     jsonb,
  item      jsonb NOT NULL DEFAULT '[]',
  dibuat    timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (ruang_id, jalan_id) REFERENCES jalan (ruang_id, id) ON DELETE CASCADE,
  UNIQUE (jalan_id, nomor)
);

CREATE TABLE anggaran_ai (
  id       smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
  batas    bigint NOT NULL CHECK (batas >= 0),
  terpakai bigint NOT NULL DEFAULT 0 CHECK (terpakai >= 0),
  dipesan  bigint NOT NULL DEFAULT 0 CHECK (dipesan >= 0)
);
INSERT INTO anggaran_ai (batas) VALUES (10000000000);

CREATE TABLE pemakaian_ai (
  id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  ruang_id      uuid REFERENCES ruang ON DELETE SET NULL,
  tujuan        text NOT NULL CHECK (tujuan IN ('baca','baca_gambar','selidik','tulis')),
  model         text NOT NULL,
  token_masuk   integer NOT NULL,
  token_cache   integer NOT NULL,
  token_keluar  integer NOT NULL,
  biaya         bigint NOT NULL CHECK (biaya >= 0),
  milidetik     integer NOT NULL,
  dibuat        timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX pemakaian_ruang_idx ON pemakaian_ai (ruang_id);

CREATE FUNCTION tolak_ubah() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'baris % tidak boleh diubah', TG_TABLE_NAME;
END $$;
CREATE TRIGGER surat_tetap BEFORE UPDATE ON surat FOR EACH ROW EXECUTE FUNCTION tolak_ubah();
CREATE TRIGGER peristiwa_tetap BEFORE UPDATE ON peristiwa FOR EACH ROW EXECUTE FUNCTION tolak_ubah();
