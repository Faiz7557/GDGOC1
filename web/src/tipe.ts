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
  jalan: { id: string; jenis: string; status: string } | null
  jalan_periksa: { id: string; status: string } | null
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

export type Bukti = {
  jenis: 'laporan' | 'pesan' | 'foto'
  rupiah?: number | null
  tanggal?: string | null
  laporan?: string
  sheet?: string
  baris?: number
  kolom?: string
  alasan?: string
  estimasi?: number
  aktual?: number
  keputusan_id?: string
  kutipan?: string
  arti?: string
  berkas_id?: string
  foto?: string
}

export type Surat = {
  id: string
  versi: number
  narasi: string
  isi: string
  nominal: number
  sidik: string
  cara: 'platform_tiruan' | 'sendiri'
  batas_tanggapan: string
  kiriman: { cara: string; tanggal: string; batas_tanggapan: string } | null
}

export type Detail = Kasus & {
  catatan: string | null
  bukti: Bukti[]
  dasar: { teks: string; sumber: string; tautan: string | null; dicek: string }
  pertanyaan: { teks: string; cara: string; keputusan_id?: string; kutipan?: string; tanggal?: string } | null
  surat: Surat | null
}
