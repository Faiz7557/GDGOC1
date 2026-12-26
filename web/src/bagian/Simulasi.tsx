import { api } from '../api'
import type { Detail } from '../tipe'
import { tulisTanggal } from './DaftarKasus'
import type { Aksi } from './Surat'

export function Simulasi({ k, sibuk, kerja }: Aksi & { k?: Detail }) {
  const kirim = (rute: string, badan: object, kabar: string) =>
    !sibuk &&
    kerja(async () => {
      await api('POST', `/simulasi/${rute}`, badan)
      return kabar
    })
  // PPh 22 tidak bernomor pesanan, jadi balasan tidak bisa dicocokkan kepadanya.
  const bisaBalas = k?.nomor_pesanan && (k.status === 'terkirim' || k.status === 'tanpa_jawaban')
  const bisaCair = k && k.nominal !== null && ['terkirim', 'tanpa_jawaban', 'dijanjikan', 'menunggu'].includes(k.status)

  return (
    <section aria-labelledby="judul-simulasi" className="simulasi">
      <h2 id="judul-simulasi">Simulasi</h2>
      <p className="bantu">Hanya di toko contoh. Tidak ada yang keluar dari aplikasi.</p>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (sibuk) return
          const hari = Number(new FormData(e.currentTarget).get('hari'))
          kerja(async () => {
            const { hari_ini } = await api<{ hari_ini: string }>('POST', '/simulasi/maju', { hari_kerja: hari })
            return `Hari ini sekarang ${tulisTanggal(hari_ini)}.`
          })
        }}
      >
        <label>
          Maju berapa hari kerja
          <input name="hari" type="number" min={1} max={20} required defaultValue={1} />
        </label>
        <button aria-disabled={sibuk}>Majukan</button>
      </form>
      {bisaBalas && (
        <div className="tombol">
          {[
            ['Balas: setuju', 'setuju'],
            ['Balas: tolak', 'tolak'],
            // Sesudah platform diam, permintaan bukti tidak diterima server.
            ...(k.status === 'terkirim' ? [['Balas: minta bukti', 'minta_bukti']] : []),
          ].map(([label, jenis]) => (
            <button
              key={jenis}
              type="button"
              aria-disabled={sibuk}
              onClick={() => kirim('balas', { kasus_id: k.id, jenis }, 'Balasan platform masuk.')}
            >
              {label}
            </button>
          ))}
        </div>
      )}
      {bisaCair && (
        <button
          type="button"
          aria-disabled={sibuk}
          onClick={() => kirim('cairkan', { kasus_id: k.id }, 'Laporan pencairan simulasi masuk.')}
        >
          Cairkan dananya
        </button>
      )}
    </section>
  )
}
