-- R62: jatah per sidik alamat IP harus bertahan walau ruangnya dihapus.
ALTER TABLE ruang ADD COLUMN sidik_alamat bytea;
ALTER TABLE pemakaian_ai ADD COLUMN sidik_alamat bytea;
CREATE INDEX pemakaian_alamat_idx ON pemakaian_ai (sidik_alamat, dibuat);

CREATE TABLE unggahan (
  sidik_alamat bytea NOT NULL,
  byte         bigint NOT NULL,
  dibuat       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX unggahan_alamat_idx ON unggahan (sidik_alamat, dibuat);

-- `terpakai` dihitung per hari kuota Gemini, yang berganti pukul 08.00 UTC (15.00 WIB).
ALTER TABLE anggaran_ai
  ADD COLUMN hari date NOT NULL DEFAULT ((now() AT TIME ZONE 'UTC') - interval '8 hours')::date;
