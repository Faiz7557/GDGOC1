import type { Kasus, NilaiStatus } from '../tipe'
import { Rupiah } from './Rupiah'
import { Status } from './Status'

const JENIS: Record<string, string> = {
  banding_menang: 'Banding',
  pesanan_gagal: 'Pesanan gagal',
  klaim_belum_cair: 'Klaim belum cair',
  pph_agustus: 'PPh Agustus',
  selisih_ongkir: 'Selisih ongkir',
}

export const KETERANGAN: Record<string, string> = {
  keputusan: 'Belum ada keputusan banding',
  arti_pesan: 'Arti pesan belum jelas',
  nominal: 'Jumlah yang disetujui belum diketahui',
  foto_timbangan: 'Butuh foto timbangan',
  laporan_agustus_september: 'Butuh laporan Agustus sampai September',
  pilihan_lewat_tenggat: 'Lewat batas klaim, lanjut atau tidak?',
  cek_laporan: 'Angka di laporan perlu dicek',
  bukti_platform: 'Platform minta bukti tambahan',
  laporan_pencairan: 'Butuh laporan pencairan',
  keberatan_pasal_14: 'Pasal 14',
  tagih_janji: 'Tagih janji',
  klaim_ongkir: 'Klaim ongkir',
  sudah_dikembalikan: 'Uangnya sudah dikembalikan',
  banding_kalah: 'Banding ditolak',
  keputusan_dibatalkan: 'Keputusan banding dibatalkan',
  pengembalian_sebagian: 'Dana dikembalikan sebagian ke pembeli',
  pesanan_berhasil: 'Pesanan berhasil, potongan wajar',
  tidak_ada_potongan: 'Tidak ada potongan',
}

const KELOMPOK: [string, NilaiStatus[]][] = [
  ['Perlu kamu', ['ditahan', 'ditolak_platform']],
  ['Siap ditinjau', ['siap']],
  ['Sedang berjalan', ['disetujui', 'terkirim', 'tanpa_jawaban', 'dijanjikan', 'menunggu']],
  ['Selesai', ['kembali', 'ditutup']],
]

const tanggal = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' })
export const tulisTanggal = (iso: string) => tanggal.format(new Date(iso))

function waktu(k: Kasus, hariIni: string) {
  if (k.status === 'menunggu' && k.janji_sampai) return `sampai ${tulisTanggal(k.janji_sampai)}`
  if (!k.tenggat || !['ditahan', 'siap'].includes(k.status)) return null
  const sisa = (Date.parse(k.tenggat) - Date.parse(hariIni)) / 86_400_000
  return sisa < 0 ? 'lewat tenggat' : sisa === 0 ? 'tenggat hari ini' : `sisa ${sisa} hari`
}

function Baris({ k, hariIni }: { k: Kasus; hariIni: string }) {
  const keterangan = KETERANGAN[k.butuh ?? k.alasan ?? k.jalur ?? '']
  const sisa = waktu(k, hariIni)
  return (
    <li>
      <a className="nomor" href={`#kasus/${k.id}`}>
        {k.nomor_pesanan ?? JENIS[k.jenis]}
      </a>
      {k.nominal !== null && <Rupiah nilai={k.nominal} />}
      <span className="rinci">
        <Status nilai={k.status} />
        {sisa && <strong>{sisa}</strong>}
        {k.nomor_pesanan && <span>{JENIS[k.jenis]}</span>}
        {keterangan && <span>{keterangan}</span>}
      </span>
    </li>
  )
}

export function DaftarKasus({ kasus, hariIni }: { kasus: Kasus[]; hariIni: string }) {
  const sah = kasus.filter((k) => k.status === 'tidak_ditagih')
  const baris = (isi: Kasus[]) => (
    <ul role="list">
      {isi.map((k) => (
        <Baris key={k.id} k={k} hariIni={hariIni} />
      ))}
    </ul>
  )
  return (
    <>
      {KELOMPOK.map(([judul, status]) => {
        const isi = kasus.filter((k) => status.includes(k.status))
        if (!isi.length) return null
        return (
          <section key={judul} aria-label={judul}>
            <h2>{judul}</h2>
            {baris(isi)}
          </section>
        )
      })}
      {sah.length > 0 && (
        <details className="sah">
          <summary>
            <h2>Potongan sah ({sah.length})</h2>
            <span className="saat-tutup">lihat alasannya</span>
            <span className="saat-buka">sembunyikan</span>
          </summary>
          {baris(sah)}
        </details>
      )}
    </>
  )
}
