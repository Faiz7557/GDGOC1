import { useEffect, useRef, useState } from 'react'
import { alir } from '../alir'
import { api, GalatApi } from '../api'
import type { Ringkasan } from '../tipe'

type Langkah = { nomor: number; judul: string; hasil: { teks?: string | null }; rencana?: string[] }
type Jalan = { rencana: string[]; langkah: Langkah[] }

const gabung = (a: Langkah[], b: Langkah[]) =>
  [...new Map([...a, ...b].map((l) => [l.nomor, l])).values()].sort((x, y) => x.nomor - y.nomor)

type Props = {
  data: Ringkasan
  tampil: boolean
  utama: boolean
  muatUlang: () => Promise<void>
  gagal: (g: GalatApi) => void
}

/** Hitungan mundurnya hanya untuk mata; pembaca layar cukup mendengar kalimat awalnya sekali. */
function Tunggu({ detik }: { detik: number }) {
  const [sisa, setSisa] = useState(detik)
  useEffect(() => {
    const t = setInterval(() => setSisa((s) => Math.max(s - 1, 0)), 1000)
    return () => clearInterval(t)
  }, [])
  const kalimat = (n: number) => `AI menunggu giliran, lanjut dalam ${n} detik.`
  return (
    <>
      <span aria-hidden="true">{kalimat(sisa)}</span>
      <span className="sr">{kalimat(detik)}</span>
    </>
  )
}

export function JejakAgen({ data, tampil, utama, muatUlang, gagal }: Props) {
  const aktif = data.jalan && data.jalan.jenis !== 'kirim' ? data.jalan : null
  const [langkah, setLangkah] = useState<Langkah[]>([])
  const [rencana, setRencana] = useState<string[]>([])
  const [bekerja, setBekerja] = useState(false)
  const [kabar, setKabar] = useState('')
  const [tunggu, setTunggu] = useState<{ detik: number; ke: number } | null>(null)
  const [galat, setGalat] = useState<GalatApi | null>(null)
  const [tertunda, setTertunda] = useState<string | null>(null)
  // Hanya langkah yang baru tiba; riwayat yang dimuat ulang tidak dibacakan.
  const [baru, setBaru] = useState<Langkah[]>([])
  const [segar, setSegar] = useState(0)
  const diganti = useRef(false)
  const henti = useRef<AbortController | null>(null)
  const banyak = useRef(0)
  banyak.current = langkah.length

  async function riwayat(id: string) {
    const j = await api<Jalan>('GET', `/jalan/${id}`)
    if (j.rencana.length) setRencana(j.rencana)
    setLangkah((lama) => gabung(lama, j.langkah))
    return j.langkah.length
  }

  const lapor = (g: GalatApi) => (g.kode === 'ruang_dihapus' ? gagal(g) : setGalat(g))

  function bersih() {
    setLangkah([])
    setBaru([])
    setRencana([])
    setKabar('')
    setGalat(null)
    setTertunda(null)
  }

  async function jalankan(id?: string) {
    if (henti.current) return
    const h = (henti.current = new AbortController())
    setBekerja(true)
    setGalat(null)
    setKabar('')
    try {
      if (id) {
        const n = await riwayat(id)
        if (n) setKabar(`Melanjutkan dari langkah ${n + 1}.`)
      } else {
        bersih()
        id = (await api<{ id: string }>('POST', '/jalan', {})).id
        await muatUlang()
      }
      const hasil = await alir(
        id,
        (nama, isi) => {
          setTunggu(nama === 'lanjut' && isi.tunggu ? { detik: isi.tunggu, ke: Date.now() } : null)
          if (nama === 'langkah') {
            const l = isi as Langkah
            setLangkah((lama) => gabung(lama, [l]))
            setBaru((lama) => [...lama, l])
            // Kosong sesaat ketika AI diganti mesin aturan; rencana lama dibiarkan sampai ada yang baru.
            if (l.rencana?.length) setRencana(l.rencana)
          }
          if (nama === 'galat') {
            diganti.current = isi.kode === 'jalan_diganti'
            setGalat(isi)
          }
        },
        h.signal,
        (k) => {
          if (k === 'sibuk') return setKabar('AI masih bekerja, ditunggu dulu.')
          setKabar(`Tersambung lagi, melanjutkan dari langkah ${banyak.current + 1}.`)
          // Gagal di sini tidak apa-apa: riwayat dibaca lagi saat selesai.
          riwayat(id!).catch(() => {})
        },
      )
      if (h.signal.aborted) return
      setTertunda(hasil === 'selesai' ? null : id)
      if (hasil === 'putus') setKabar('Sambungan terputus.')
      if (hasil === 'sibuk') setKabar('AI masih bekerja. Coba lanjutkan sebentar lagi.')
      if (hasil === 'selesai') {
        await riwayat(id)
        setKabar('')
      }
    } catch (e) {
      const g = e as GalatApi
      if (g.kode === 'ruang_dihapus') return gagal(g)
      if (g.kode === 'jaringan') setTertunda(id ?? null)
      setGalat(g)
    }
    henti.current = null
    setBekerja(false)
    setTunggu(null)
    // Jalan pengganti baru dimuat bila penjual memintanya.
    if (!diganti.current) await muatUlang().catch(lapor)
  }

  async function muatPengganti() {
    try {
      await muatUlang()
    } catch (e) {
      const g = e as GalatApi
      return lapor(g.kode === 'ruang_dihapus' ? g : new GalatApi('jalan_diganti', g.pesan))
    }
    bersih()
    diganti.current = false
    setSegar((s) => s + 1)
  }

  useEffect(() => () => henti.current?.abort(), [])

  useEffect(() => {
    // Toko contoh diulang: jejaknya ikut hilang.
    if (!data.jalan) {
      henti.current?.abort()
      henti.current = null
      setBekerja(false)
      setTunggu(null)
      diganti.current = false
      bersih()
    } else if (diganti.current) return
    else if (aktif?.status === 'jalan') jalankan(aktif.id)
    else if (aktif?.status === 'selesai' && !banyak.current) riwayat(aktif.id).catch(lapor)
  }, [aktif?.id, !data.jalan, segar])

  const lanjutkan = tertunda ?? (aktif?.status === 'jalan' ? aktif.id : undefined)
  const terganti = galat?.kode === 'jalan_diganti'

  return (
    <div className="agen">
      {(tampil || bekerja || lanjutkan) && !terganti && (
        <button
          type="button"
          className={utama || lanjutkan ? 'utama' : undefined}
          aria-disabled={bekerja}
          onClick={() => jalankan(lanjutkan)}
        >
          {bekerja ? 'Memeriksa…' : lanjutkan ? 'Lanjutkan' : 'Periksa laporan'}
        </button>
      )}
      <p role="status">
        {kabar} {tunggu && <Tunggu key={tunggu.ke} detik={tunggu.detik} />}
      </p>
      {galat && (
        <div className="galat" role="alert">
          <p>{galat.pesan}</p>
          {terganti && (
            <button type="button" onClick={muatPengganti}>
              Muat keadaan terbaru
            </button>
          )}
        </div>
      )}
      <div className="jejak">
        {rencana.length > 0 && (
          <>
            <h2 id="judul-rencana">Rencana</h2>
            <ol aria-labelledby="judul-rencana" className="rencana">
              {rencana.map((r, i) => (
                <li key={i}>{r}</li>
              ))}
            </ol>
          </>
        )}
        {langkah.length > 0 && <h2>Jejak agen</h2>}
        <ol role="list" aria-label="Jejak agen" className="langkah">
          {langkah.map((l) => (
            <li key={l.nomor}>
              <strong>{l.judul}</strong>
              {/* Teks rencana sudah tampil di atas sebagai daftar. */}
              {l.hasil.teks && l.hasil.teks !== rencana.join('; ') && <span>{l.hasil.teks}</span>}
            </li>
          ))}
        </ol>
        {bekerja && !tunggu && <p className="bantu">Sedang dikerjakan…</p>}
        <div data-testid="pengumuman" aria-live="polite" className="sr">
          {baru.map((l) => (
            <p key={l.nomor}>
              {l.judul}. {l.hasil.teks}
            </p>
          ))}
        </div>
      </div>
    </div>
  )
}
