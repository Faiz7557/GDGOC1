import { useEffect, useRef, useState } from 'react'
import { api, GalatApi } from './api'
import { Data } from './halaman/Data'
import { Kasus } from './halaman/Kasus'
import { MejaKerja } from './halaman/MejaKerja'
import { MEREK } from './merek'
import type { Ringkasan } from './tipe'

const muat = () => api<Ringkasan>('GET', '/ruang')
// Di luar komponen: dua GET pertama yang bersamaan akan membuat dua ruang.
const awal = muat()

export function App() {
  const [data, setData] = useState<Ringkasan | null>(null)
  const [galat, setGalat] = useState<GalatApi | null>(null)
  const [sibuk, setSibuk] = useState(false)
  const [hash, setHash] = useState(location.hash)
  const pindahFokus = useRef(false)

  const dihapus = galat?.kode === 'ruang_dihapus'
  const meja = data && data.mode !== 'kosong'

  function gagal(g: GalatApi) {
    setGalat(g)
    if (g.kode === 'ruang_dihapus') setData(null)
  }

  useEffect(() => {
    awal.then(setData, gagal)
    const pindah = () => {
      pindahFokus.current = true
      setHash(location.hash)
    }
    addEventListener('hashchange', pindah)
    return () => removeEventListener('hashchange', pindah)
  }, [])

  useEffect(() => {
    if (!pindahFokus.current) return
    pindahFokus.current = false
    document.querySelector('h1')?.focus()
  }, [data, hash])

  async function jalankan(kerja: () => Promise<void>) {
    if (sibuk) return
    setSibuk(true)
    setGalat(null)
    try {
      await kerja()
    } catch (g) {
      gagal(g as GalatApi)
    }
    setSibuk(false)
  }

  // Sesudah data dihapus belum ada ruang, jadi GET dulu yang membuatnya.
  const isiContoh = () =>
    jalankan(async () => {
      if (!data) await muat()
      await api('POST', '/ruang/contoh')
      pindahFokus.current = true
      location.hash = ''
      setData(await muat())
    })

  const pakaiSendiri = () =>
    jalankan(async () => {
      if (!data) setData(await muat())
      location.hash = 'data'
    })

  const hapus = () =>
    jalankan(async () => {
      await api('DELETE', '/ruang')
      // Dikosongkan dulu: bila GET berikutnya gagal, data yang sudah dihapus tidak boleh tetap tampil.
      setData(null)
      const baru = await muat()
      pindahFokus.current = true
      setData(baru)
    })

  const peringatan = galat && !dihapus && (
    <p className="galat" role="alert">
      {galat.pesan}{' '}
      <button type="button" onClick={() => location.reload()}>
        Muat ulang
      </button>
    </p>
  )

  const muatUlang = async () => setData(await muat())
  if (data && hash === '#data') return <Data data={data} muatUlang={muatUlang} gagal={gagal} />
  const idKasus = hash.startsWith('#kasus/') && hash.slice(7)
  if (meja && idKasus) return <Kasus key={idKasus} id={idKasus} data={data} muatUlang={muatUlang} gagal={gagal} />

  if (meja)
    return (
      <>
        {peringatan}
        <MejaKerja
          data={data}
          sibuk={sibuk}
          ulang={isiContoh}
          hapus={hapus}
          jalankan={jalankan}
          muatUlang={muatUlang}
          gagal={gagal}
        />
      </>
    )

  if (!data && !galat) return <p className="muat">Memuat…</p>

  return (
    <main className="depan">
      <p className="merek">{MEREK}</p>
      {peringatan}
      {dihapus && (
        <p className="galat" role="status">
          {galat.pesan} Mulai lagi di bawah.
        </p>
      )}
      <h1 tabIndex={-1}>Potongan mana yang salah, dan berapa yang bisa ditagih?</h1>
      <div className="pilihan">
        <button type="button" className="utama" onClick={isiContoh} aria-disabled={sibuk}>
          Coba dengan toko contoh
        </button>
        <button type="button" onClick={pakaiSendiri} aria-disabled={sibuk}>
          Pakai laporan saya
        </button>
      </div>
      <p role="status">{sibuk ? 'Menyiapkan…' : ''}</p>
      <p className="catatan">
        Tanpa akun. Data dihapus otomatis setelah 24 jam.
        {data?.mode_ai &&
          ' Semua pesan, gambar, dan rincian pesanan yang diperiksa dibaca Gemini dari Google, paket gratis. Google boleh memakainya untuk memperbaiki produknya.'}{' '}
        Jangan tempel data pribadi pembeli.
      </p>
    </main>
  )
}
