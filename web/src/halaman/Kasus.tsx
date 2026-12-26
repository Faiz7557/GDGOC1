import { useEffect, useRef, useState } from 'react'
import { alir } from '../alir'
import { api, GalatApi } from '../api'
import { Bukti } from '../bagian/Bukti'
import { KETERANGAN, tulisTanggal } from '../bagian/DaftarKasus'
import { Pertanyaan } from '../bagian/Pertanyaan'
import { Rupiah } from '../bagian/Rupiah'
import { Simulasi } from '../bagian/Simulasi'
import { Status } from '../bagian/Status'
import { Surat, type Kabar } from '../bagian/Surat'
import { MEREK } from '../merek'
import type { Detail, Ringkasan, Surat as IsiSurat } from '../tipe'

const JUDUL: Record<string, string> = {
  banding_menang: 'Banding menang, ongkir retur tetap dipotong',
  pesanan_gagal: 'Pesanan gagal, biaya tetap dipotong',
  klaim_belum_cair: 'Klaim disetujui, dananya belum cair',
  pph_agustus: 'PPh 22 Agustus belum kembali penuh',
  selisih_ongkir: 'Ongkir dipotong lebih besar dari perkiraan',
}

type Langkah = { nomor: number; judul: string; hasil: { teks?: string | null } }
type Jejak = { jalan: string; nomor: number; teks: string }
const SIBUK = 'AI masih bekerja, ditunggu dulu.'
const barisJejak = (jalan: string, l: Langkah) => ({ jalan, nomor: l.nomor, teks: `${l.judul}. ${l.hasil.teks ?? ''}` })

type Props = { id: string; data: Ringkasan; muatUlang: () => Promise<void>; gagal: (g: GalatApi) => void }

export function Kasus({ id, data, muatUlang, gagal }: Props) {
  const [k, setK] = useState<Detail | null>(null)
  const [galat, setGalat] = useState<GalatApi | null>(null)
  const [kabar, setKabar] = useState('')
  const [sibuk, setSibuk] = useState(false)
  const [sorot, setSorot] = useState(false)
  const [jalanBaru, setJalanBaru] = useState<string | null>(null)
  const berjalanDi = data.jalan?.status === 'jalan' ? data.jalan : null
  const jalanKirim = berjalanDi?.jenis === 'kirim' ? berjalanDi.id : null
  const jalanPeriksa = berjalanDi && berjalanDi.jenis !== 'kirim' ? berjalanDi.id : null
  const jalanId = jalanKirim ?? jalanBaru
  const henti = useRef(new AbortController())
  const [jejak, setJejak] = useState<Jejak[]>([])
  const [alasanUntuk, setAlasanUntuk] = useState<'tutup' | 'buka'>('tutup')
  const dialog = useRef<HTMLDialogElement>(null)
  const berjalan = useRef(false)
  const judul = useRef<HTMLHeadingElement>(null)

  const muat = async () => {
    const baru = await api<Detail>('GET', `/kasus/${id}`)
    setK(baru)
    return baru
  }
  const segarkan = () => muatUlang().then(muat)
  const tulis = (g: GalatApi) => (g.kode === 'ruang_dihapus' ? gagal(g) : setGalat(g))

  useEffect(() => {
    // Ringkasan juga: jalan yang sedang berjalan harus yang terbaru.
    segarkan().catch(tulis)
    // Jalan kirim yang tertinggal sesudah suratnya terkirim akan menahan persetujuan berikutnya.
    if (jalanKirim && !data.kasus.some((x) => x.status === 'disetujui')) alir(jalanKirim, () => {}).catch(tulis)
    return () => henti.current.abort()
  }, [])

  const ada = !!k
  useEffect(() => {
    if (ada) judul.current?.focus()
  }, [ada])

  useEffect(() => {
    if (sorot) document.querySelector<HTMLElement>('.bukti [aria-current]')?.focus()
  }, [sorot])

  // Balasan platform bisa datang lewat tombol di bawah, sedangkan pertanyaannya muncul di atas.
  const balasan = k?.status !== 'ditahan' ? k?.pertanyaan?.keputusan_id : undefined
  useEffect(() => {
    if (balasan) document.querySelector('.tanya')!.scrollIntoView({ block: 'center' })
  }, [balasan])

  async function kerja(aksi: () => Promise<Kabar>) {
    if (berjalan.current) return
    berjalan.current = true
    setSibuk(true)
    setGalat(null)
    setKabar('')
    try {
      const hasil = await aksi()
      // Ringkasan dulu: dalam mode tanpa AI, GET /ruang yang membaca data baru dan memperbarui kasus.
      await muatUlang()
      const baru = await muat()
      setKabar((typeof hasil === 'function' ? hasil(baru) : hasil) || '')
    } catch (e) {
      const g = e as GalatApi
      setKabar('')
      tulis(g)
      // `surat_berubah` sengaja tidak dimuat ulang: versi baru hanya tampil bila penjual memintanya.
      if (['sudah_terkirim', 'status_tidak_sah', 'susun'].includes(g.kode)) await segarkan().catch(tulis)
      if (g.kode === 'agen_sedang_jalan') await muatUlang().catch(tulis)
    }
    berjalan.current = false
    setSibuk(false)
    // Tombol yang baru ditekan bisa ikut hilang; fokus jangan jatuh ke awal dokumen.
    requestAnimationFrame(() => document.activeElement === document.body && judul.current?.focus({ preventScroll: true }))
  }

  // Langkah yang tersimpan saat sambungan hilang hanya ada di riwayat server.
  async function bacaJejak(jalan: string) {
    const { langkah } = await api<{ langkah: Langkah[] }>('GET', `/jalan/${jalan}`)
    setJejak((j) => [...j.filter((x) => x.jalan !== jalan), ...langkah.map((l) => barisJejak(jalan, l))])
  }

  async function kirim(jalan: string) {
    setKabar('Mengirim…')
    let pesan = ''
    const hasil = await alir(jalan, (nama, isi) => {
      if (nama === 'langkah')
        setJejak((j) => [...j.filter((x) => x.jalan !== jalan || x.nomor !== isi.nomor), barisJejak(jalan, isi)])
      if (nama === 'galat') pesan = isi.pesan
    }, undefined, (k) => {
      setKabar(k === 'sibuk' ? SIBUK : 'Mengirim…')
      if (k === 'sambung') bacaJejak(jalan).catch(() => {})
    })
    if (hasil === 'galat') setGalat(new GalatApi('kirim', pesan))
    if (hasil === 'selesai') await bacaJejak(jalan)
  }

  const kabarKirim = (k: Detail) => (k.status === 'terkirim' ? 'Surat terkirim.' : 'Surat belum terkirim.')

  const setujui = (s: IsiSurat) =>
    kerja(async () => {
      const { jalan_id } = await api<{ jalan_id: string }>('POST', `/kasus/${id}/setujui`, {
        surat_id: s.id,
        sidik: s.sidik,
      })
      setJalanBaru(jalan_id)
      // Izin sudah tersimpan; terkirim atau tidaknya baru dikatakan oleh server sesudah ini.
      setK((lama) => lama && { ...lama, status: 'disetujui' })
      await kirim(jalan_id)
      return kabarKirim
    })

  const susun = () =>
    kerja(async () => {
      setKabar('Menyusun surat…')
      const jalan = jalanPeriksa ?? (await api<{ id: string }>('POST', '/jalan', {})).id
      let pesan = ''
      const sinyal = henti.current.signal
      const hasil = await alir(
        jalan,
        (nama, isi) => {
          if (nama === 'langkah') setKabar(`${isi.judul}…`)
          if (nama === 'lanjut' && isi.tunggu) setKabar(`AI menunggu giliran, lanjut dalam ${isi.tunggu} detik.`)
          if (nama === 'galat') pesan = isi.pesan
        },
        sinyal,
        (k) => k === 'sibuk' && setKabar(SIBUK),
      )
      if (sinyal.aborted) return
      if (hasil === 'sibuk') throw new GalatApi('susun', 'AI masih bekerja. Coba lanjutkan sebentar lagi.')
      if (hasil !== 'selesai') throw new GalatApi('susun', pesan || 'Terputus sebelum surat selesai disusun.')
      return (k: Detail) =>
        k.surat ? 'Surat disusun.' : 'Pemeriksaan selesai, tetapi surat untuk kasus ini belum tersusun.'
    })

  // Lewat fetch, supaya galat server tidak tersimpan sebagai berkas.
  const unduh = () =>
    kerja(async () => {
      const balasan = await fetch(`/api/kasus/${id}/berkas-sengketa`, { cache: 'no-store' }).catch(() => null)
      if (!balasan?.ok) {
        const isi = await balasan?.json().catch(() => null)
        throw new GalatApi(isi?.kode ?? 'gangguan', isi?.pesan ?? 'Ada gangguan. Coba lagi.')
      }
      const url = URL.createObjectURL(await balasan.blob())
      const nama = /filename="([^"]+)"/.exec(balasan.headers.get('content-disposition') ?? '')?.[1]
      Object.assign(document.createElement('a'), { href: url, download: nama ?? 'berkas-sengketa.txt' }).click()
      setTimeout(() => URL.revokeObjectURL(url))
    })

  const tanyaAlasan = (untuk: 'tutup' | 'buka') => {
    setAlasanUntuk(untuk)
    dialog.current!.showModal()
  }

  const peringatan = galat && (
    <div className="galat" role="alert">
      <p>
        {galat.kode !== 'sudah_terkirim'
          ? galat.pesan
          : k?.status === 'terkirim'
            ? 'Surat ini sudah terkirim.'
            : 'Surat ini sudah disetujui.'}
      </p>
      {galat.kode === 'surat_berubah' && (
        <button type="button" onClick={() => kerja(async () => {})}>
          Tinjau versi terbaru
        </button>
      )}
    </div>
  )

  const aksi = { sibuk, kerja }
  const jangan = () => tanyaAlasan('tutup')
  // Kasus terkirim juga bisa bertanya (arti balasan), tanpa menyembunyikan suratnya.
  const tanya = k?.pertanyaan
  const gantiSurat = k?.status === 'ditahan' && tanya
  const terpakai = k?.status === 'siap' && !!k.surat?.kiriman
  const galatDiBawah = k?.status === 'siap' && !!k.surat && !terpakai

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
      <main className="kasus">
        <p role="status" className="kabar">
          {kabar}
        </p>
        {!k && peringatan}
        {k && (
          <>
            <h1 ref={judul} tabIndex={-1}>
              <span className="nomor">{k.nomor_pesanan ?? 'PPh 22'}</span>
              <Status nilai={k.status} />
            </h1>
            {k.nominal !== null && (
              <button type="button" className="total" aria-pressed={sorot} onClick={() => setSorot(!sorot)}>
                <Rupiah nilai={k.nominal} />
                <span className="sr">, lihat sumbernya</span>
              </button>
            )}
            <p>{JUDUL[k.jenis]}</p>

            {k.status === 'disetujui' && (
              <div className="peringatan belum">
                <strong>Disetujui, belum terkirim</strong>
                <div className="tombol">
                  {jalanId && (
                    <button
                      type="button"
                      className="utama"
                      aria-disabled={sibuk}
                      onClick={() =>
                        kerja(async () => {
                          await kirim(jalanId)
                          return kabarKirim
                        })
                      }
                    >
                      Lanjutkan
                    </button>
                  )}
                  <button
                    type="button"
                    aria-disabled={sibuk}
                    onClick={() => kerja(async () => void (await api('POST', `/kasus/${id}/batal-setuju`)))}
                  >
                    Batalkan persetujuan
                  </button>
                </div>
              </div>
            )}
            {jejak.length > 0 && (
              <ul role="list" aria-label="Jejak agen" className="jejak">
                {jejak.map((j) => (
                  <li key={`${j.jalan} ${j.nomor}`}>{j.teks}</li>
                ))}
              </ul>
            )}
            {k.status === 'menunggu' && k.janji_sampai && <p>Dijanjikan masuk sampai {tulisTanggal(k.janji_sampai)}.</p>}
            {k.status === 'tidak_ditagih' && <p>{KETERANGAN[k.alasan ?? '']}</p>}
            {k.status === 'tanpa_jawaban' && k.jalur === 'keberatan_pasal_14' && (
              <p>
                Keberatanmu dianggap diterima secara administratif. Uangnya belum tentu otomatis kembali.
              </p>
            )}
            {(k.status === 'tanpa_jawaban' || terpakai) && k.surat && (
              <button
                type="button"
                aria-disabled={sibuk}
                onClick={() => kerja(async () => void (await api('POST', `/kasus/${id}/surat`, { narasi: k.surat!.narasi })))}
              >
                Buat surat lanjutan
              </button>
            )}
            {(k.status === 'tanpa_jawaban' || k.status === 'ditolak_platform') && (
              <div className="sengketa">
                <button type="button" aria-disabled={sibuk} onClick={unduh}>
                  Unduh berkas sengketa
                </button>
                <p className="bantu">
                  Aplikasi tidak mengirim apa pun ke Kemendag. Berkas ini bukan nasihat hukum.
                </p>
              </div>
            )}
            {k.status === 'ditolak_platform' && (
              <button
                type="button"
                aria-disabled={sibuk}
                onClick={() => kerja(async () => void (await api('POST', `/kasus/${id}/ajukan-lagi`)))}
              >
                Ajukan lagi
              </button>
            )}
            {!galatDiBawah && !tanya && peringatan}

            <div className="dua">
              <Bukti k={k} sorot={sorot} />
              <div>
                {tanya && (
                  <Pertanyaan
                    key={`${k.id} ${k.butuh}`}
                    k={k}
                    hariIni={data.hari_ini}
                    modeAi={data.mode_ai}
                    peringatan={peringatan}
                    tutup={jangan}
                    {...aksi}
                  />
                )}
                {!gantiSurat && k.surat && (
                  <Surat
                    key={k.surat.id}
                    k={k}
                    s={k.surat}
                    hariIni={data.hari_ini}
                    basi={galat?.kode === 'surat_berubah'}
                    peringatan={galatDiBawah && peringatan}
                    setujui={setujui}
                    jangan={jangan}
                    kabari={setKabar}
                    {...aksi}
                  />
                )}
                {k.status === 'siap' && !k.surat && (
                  <div className="kotak">
                    <p>Surat belum disusun.</p>
                    {data.mode_ai && <p>AI memeriksa semua kasus, bukan hanya ini, dan memakai jatah harian.</p>}
                    <button type="button" className="utama" aria-disabled={sibuk} onClick={susun}>
                      {jalanPeriksa ? 'Lanjutkan' : data.mode_ai ? 'Periksa laporan dan susun surat' : 'Susun surat'}
                    </button>
                  </div>
                )}
              </div>
            </div>

            {['ditahan', 'menunggu', 'disetujui'].includes(k.status) || (k.status === 'siap' && (!k.surat || terpakai)) ? (
              <button type="button" aria-disabled={sibuk} onClick={() => !sibuk && jangan()}>
                Jangan tagih
              </button>
            ) : null}
            {k.status === 'ditutup' && (
              <button type="button" aria-disabled={sibuk} onClick={() => !sibuk && tanyaAlasan('buka')}>
                Buka lagi
              </button>
            )}
            {data.mode === 'contoh' && <Simulasi k={k} {...aksi} />}
          </>
        )}
      </main>

      <dialog ref={dialog} aria-labelledby="judul-alasan">
        <h2 id="judul-alasan">{alasanUntuk === 'tutup' ? 'Jangan tagih kasus ini?' : 'Buka lagi kasus ini?'}</h2>
        <form
          method="dialog"
          onSubmit={(e) => {
            const isian = e.currentTarget
            const alasan = String(new FormData(isian).get('alasan')).trim()
            if ((e.nativeEvent as SubmitEvent).submitter?.getAttribute('value') === 'batal') return isian.reset()
            if (!alasan) return e.preventDefault()
            isian.reset()
            kerja(async () => void (await api('POST', `/kasus/${id}/${alasanUntuk}`, { alasan })))
          }}
        >
          <label>
            Alasan
            <textarea name="alasan" rows={3} required maxLength={500} />
          </label>
          <button value="batal" formNoValidate>
            Batal
          </button>
          <button className="bahaya">{alasanUntuk === 'tutup' ? 'Jangan tagih' : 'Buka lagi'}</button>
        </form>
      </dialog>
    </>
  )
}
