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

export type Laporan = {
  id: string
  jenis: 'penghasilan' | 'pesanan'
  nama: string
  dari: string | null
  sampai: string | null
  pesanan: number
  dilewati: number
  peringatan: { pesan: string; sheet: string | null; baris: number | null }[]
}

export type Keputusan = {
  id: string
  nomor_pesanan: string
  jenis: string
  nominal: number | null
  dibaca_oleh: string
}

export type Pesan = {
  id: string
  asal: string
  teks: string
  tanggal: string
  dibenarkan: boolean
  dibaca: boolean
  keputusan: Keputusan[]
}

export type IsiData = { laporan: Laporan[]; pesan: Pesan[] }
