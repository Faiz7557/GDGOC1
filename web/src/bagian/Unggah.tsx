import { useState, type ReactNode } from 'react'
import { api, GalatApi } from '../api'
import type { Kerja } from '../halaman/Data'
import type { Laporan } from '../tipe'
import { tulisTanggal } from './DaftarKasus'

const MAKS_BYTE = 4 * 1024 * 1024

type Props = { laporan?: Laporan[]; sibuk: boolean; kerja: Kerja; galat: ReactNode }

export function Unggah({ laporan, sibuk, kerja, galat }: Props) {
  const [kabar, setKabar] = useState('')

  const unggah = (berkas: File[]) =>
    kerja('laporan', async () => {
      setKabar('')
      const salah: string[] = []
      for (const b of berkas) {
        try {
          if (b.size > MAKS_BYTE) {
            throw new GalatApi('berkas_terlalu_besar', 'Berkas terlalu besar. Unduh per minggu, lalu unggah satu per satu.')
          }
          const badan = new FormData()
          badan.append('berkas', b)
          await api('POST', '/laporan', badan)
        } catch (g) {
          const e = g as GalatApi
          if (e.kode === 'ruang_dihapus') throw e
          salah.push(`${b.name}: ${e.pesan}`)
        }
      }
      if (salah.length) throw new GalatApi('unggah', salah.join('\n'))
      return { kabar: 'Laporan sudah masuk.' }
    })

  const hapus = (l: Laporan) => {
    if (sibuk || !confirm(`Hapus ${l.nama}? Baris dari laporan ini ikut hilang.`)) return
    kerja('laporan', async () => {
      setKabar('')
      const balasan = await api<{ peringatan: { pesan: string }[] }>('DELETE', `/laporan/${l.id}`)
      setKabar(balasan.peringatan.map((p) => p.pesan).join(' '))
      return { kabar: 'Laporan dihapus.', fokus: 'judul-laporan' }
    })
  }

  return (
    <section aria-label="Laporan">
      <h2 id="judul-laporan" tabIndex={-1}>
        Laporan
      </h2>
      <div className="kotak">
        <label>
          Berkas laporan (.xlsx)
          <input
            type="file"
            accept=".xlsx"
            multiple
            aria-describedby="batas-laporan"
            aria-disabled={sibuk}
            onClick={(e) => sibuk && e.preventDefault()}
            onChange={(e) => {
              const berkas = [...e.target.files!]
              e.target.value = ''
              if (berkas.length) unggah(berkas)
            }}
          />
        </label>
        <p id="batas-laporan" className="bantu">
          Laporan penghasilan dan ekspor pesanan dari Seller Centre. Maks. 4 MB dan 2.000 pesanan per berkas, paling banyak 20 laporan.
        </p>
      </div>
      {galat}
      {kabar && (
        <p className="peringatan" role="status">
          {kabar}
        </p>
      )}
      {laporan?.length === 0 && <p className="bantu">Belum ada laporan.</p>}
      {!!laporan?.length && (
        <ul role="list">
          {laporan.map((l) => (
            <li key={l.id}>
              <span className="nomor">{l.nama}</span>
              <button type="button" aria-label={`Hapus ${l.nama}`} aria-disabled={sibuk} onClick={() => hapus(l)}>
                Hapus
              </button>
              <p className="rinci">
                <span>{l.jenis === 'pesanan' ? 'Ekspor pesanan' : 'Laporan penghasilan'}</span>
                {l.dari && l.sampai && (
                  <span>
                    {tulisTanggal(l.dari)} sampai {tulisTanggal(l.sampai)}
                  </span>
                )}
                <span>{l.pesanan} pesanan</span>
                {l.dilewati > 0 && <span>{l.dilewati} baris sudah ada di laporan lain</span>}
              </p>
              {l.peringatan.map((p, i) => (
                <p key={i} className="peringatan">
                  {p.pesan}
                  {p.sheet && ` (${p.sheet}${p.baris ? `, baris ${p.baris}` : ''})`}
                </p>
              ))}
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
