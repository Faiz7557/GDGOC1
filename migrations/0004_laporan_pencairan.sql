ALTER TABLE kasus
  DROP CONSTRAINT kasus_butuh_check,
  ADD CONSTRAINT kasus_butuh_check CHECK (butuh IN ('keputusan','arti_pesan','nominal',
    'foto_timbangan','laporan_agustus_september','pilihan_lewat_tenggat','cek_laporan',
    'bukti_platform','laporan_pencairan'));
