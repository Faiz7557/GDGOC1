export type NilaiStatus =
  | 'ditahan'
  | 'menunggu'
  | 'tidak_ditagih'
  | 'siap'
  | 'disetujui'
  | 'terkirim'
  | 'tanpa_jawaban'
  | 'dijanjikan'
  | 'ditolak_platform'
  | 'kembali'
  | 'ditutup'

export type Kasus = {
  id: string
  nomor_pesanan: string | null
  jenis: string
  status: NilaiStatus
  nominal: number | null
  jalur: string | null
  butuh: string | null
  alasan: string | null
  tenggat: string | null
  janji_sampai: string | null
}

export type Ringkasan = {
  jumlah_pesanan: number
  angka: { bisa_ditagih: number; sedang_ditagih: number; kembali: number; butuh_jawaban: number }
  kasus: Kasus[]
  jalan: { id: string; status: string } | null
  mode: 'kosong' | 'contoh' | 'sendiri'
  mode_ai: boolean
  hari_ini: string
}
