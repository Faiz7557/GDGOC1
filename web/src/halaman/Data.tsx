import { useEffect, useRef, useState } from 'react'
import { api, GalatApi } from '../api'
import { tulisTanggal } from '../bagian/DaftarKasus'
import { TempelPesan } from '../bagian/TempelPesan'
import { Unggah } from '../bagian/Unggah'
import { MEREK } from '../merek'
import type { IsiData, Ringkasan } from '../tipe'

type Selesai = { kabar: string; fokus?: string }
/**
 * Menjalankan satu perubahan, lalu memuat ulang. `kotak` menentukan tempat galatnya tampil: 'laporan', 'pesan',
 * atau id satu pesan. `false` bila gagal atau masih ada yang berjalan.
 */
export type Kerja = (kotak: string, aksi: () => Promise<Selesai>) => Promise<boolean>

type Props = { data: Ringkasan; muatUlang: () => Promise<void>; gagal: (g: GalatApi) => void }

export function Data({ data, muatUlang, gagal }: Props) {
  const [isi, setIsi] = useState<IsiData | null>(null)
  const [galat, setGalat] = useState<{ kotak: string; teks: string } | null>(null)
  const [selesai, setSelesai] = useState<Selesai>({ kabar: '' })
  const [sibuk, setSibuk] = useState(false)
  const berjalan = useRef(false)

  const tulis = (kotak: string, g: GalatApi) => {
    if (g.kode === 'ruang_dihapus') return gagal(g)
    setGalat({ kotak, teks: g.kode === 'terlalu_sering' ? 'Terlalu sering. Coba lagi sebentar lagi.' : g.pesan })
  }
  const muatIsi = async () => setIsi(await api<IsiData>('GET', '/data'))

  useEffect(() => {
    muatIsi().catch((g) => tulis('laporan', g))
  }, [])

  // Sesudah render, karena sasaran fokus bisa baru muncul dari muat ulang.
  useEffect(() => {
    if (selesai.fokus) document.getElementById(selesai.fokus)?.focus()
  }, [selesai])

  const kerja: Kerja = async (kotak, aksi) => {
    if (berjalan.current) return false
    berjalan.current = true
    setSibuk(true)
    setGalat(null)
    setSelesai({ kabar: '' })
    let hasil: Selesai | undefined
    try {
      hasil = await aksi()
    } catch (g) {
      tulis(kotak, g as GalatApi)
      // Memuat ulang sesudah ini akan membuat ruang baru tanpa diminta.
      if ((g as GalatApi).kode === 'ruang_dihapus') return false
    }
    // Juga sesudah gagal: dari beberapa berkas, sebagian bisa sudah masuk.
    try {
      await Promise.all([muatIsi(), muatUlang()])
    } catch (g) {
      if (hasil || (g as GalatApi).kode === 'ruang_dihapus') tulis(kotak, g as GalatApi)
    }
    berjalan.current = false
    setSibuk(false)
    if (hasil) setSelesai(hasil)
    return !!hasil
  }

  const peringatan = (kotak: string) =>
    galat?.kotak === kotak && (
      <p className="galat" role="alert">
        {galat.teks}
      </p>
    )

  return (
    <>
      <header>
        <p className="merek">{MEREK}</p>
        <p>
          {data.mode === 'contoh' ? 'Toko contoh' : 'Datamu'}, {tulisTanggal(data.hari_ini)}
          {!data.mode_ai && <span className="tanda">Mode tanpa AI</span>}
        </p>
        <nav>
          <a href="#">Meja kerja</a>
        </nav>
      </header>
      <main className="data">
        <h1 tabIndex={-1}>Data</h1>
        {data.mode === 'contoh' && (
          <p className="peringatan">Mengulang toko contoh menghapus data yang kamu tambahkan di sini.</p>
        )}
        <p role="status">{sibuk ? 'Memproses…' : selesai.kabar}</p>
        <Unggah laporan={isi?.laporan} sibuk={sibuk} kerja={kerja} galat={peringatan('laporan')} />
        <TempelPesan data={data} pesan={isi?.pesan} sibuk={sibuk} kerja={kerja} peringatan={peringatan} />
      </main>
    </>
  )
}
