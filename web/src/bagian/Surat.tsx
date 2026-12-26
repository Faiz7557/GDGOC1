import { useEffect, useRef, useState, type ReactNode } from 'react'
import { api, GalatApi } from '../api'
import type { Detail, Surat as IsiSurat } from '../tipe'
import { tulisTanggal } from './DaftarKasus'
import { Rupiah } from './Rupiah'

/** Fungsi: kabarnya baru bisa disusun sesudah status dari server terbaca. */
export type Kabar = string | void | ((k: Detail) => string)
export type Aksi = { sibuk: boolean; kerja: (aksi: () => Promise<Kabar>) => void }

type Props = Aksi & {
  k: Detail
  s: IsiSurat
  hariIni: string
  basi: boolean
  peringatan: ReactNode
  setujui: (s: IsiSurat) => void
  jangan: () => void
  kabari: (teks: string) => void
}

/** Bukti utama diambil dari isi surat sendiri, sesudah narasi, supaya tidak bisa berbeda dari yang disetujui. */
function buktiUtama(ekor: string) {
  const pesan = [...ekor.matchAll(/^- Pesan platform tanggal .*?: "([\s\S]*?)"$/gm)].pop()
  return pesan ? pesan[1] : /^Rincian dari laporan:\n- (.*)$/m.exec(ekor)?.[1]
}

export function Surat({ k, s, hariIni, sibuk, basi, kerja, peringatan, setujui, jangan, kabari }: Props) {
  const [narasi, setNarasi] = useState(s.narasi)
  const [dikirim, setDikirim] = useState(hariIni)
  const [lengkap, setLengkap] = useState(false)
  const [terpotong, setTerpotong] = useState(false)
  const kutipan = useRef<HTMLQuoteElement>(null)

  // Dengan baris kosong pengapitnya: kata-kata narasi bisa juga ada di kepala surat.
  const [kepala, ekor] = s.isi.split(`\n\n${s.narasi}\n\n`).map((b) => b.trim())
  // `siap` lagi sesudah dikirim: surat ini sudah terpakai, yang boleh disetujui cuma versi lanjutannya.
  const baru = k.status === 'siap' && !s.kiriman
  const kepada = /^Kepada: (.*)$/m.exec(kepala)?.[1]
  const berubah = narasi !== s.narasi
  const tertahan = sibuk || berubah || basi
  const sendiri = s.cara === 'sendiri'

  useEffect(() => {
    const ukur = () => {
      const e = kutipan.current
      if (e) setTerpotong(e.scrollHeight > e.clientHeight + 1)
    }
    ukur()
    addEventListener('resize', ukur)
    return () => removeEventListener('resize', ukur)
  }, [s.isi, k.status])

  const simpan = () =>
    kerja(async () => {
      const baru = await api<Detail>('POST', `/kasus/${k.id}/surat`, { narasi }).catch((g: GalatApi) => {
        // Pesan server cuma "Isian belum benar", tidak menyebut apa yang dilarang di narasi.
        if (g.kode !== 'masukan_salah') throw g
        throw new GalatApi(g.kode, 'Isi surat tidak boleh kosong dan harus tanpa angka, "Rp", janji hasil, atau ancaman.')
      })
      // Server merapikan spasi; tanpa ini draf yang isinya sama terus dianggap belum disimpan.
      setNarasi(baru.surat!.narasi)
      return 'Versi baru disimpan.'
    })

  // Tanpa `kerja`: memuat ulang akan mengganti surat yang sedang ditinjau.
  const salin = () =>
    navigator.clipboard.writeText(s.isi).then(
      () => kabari('Surat disalin.'),
      () => kabari('Tidak bisa menyalin otomatis. Pakai tombol Unduh.'),
    )

  const unduh = () => {
    const a = document.createElement('a')
    a.href = URL.createObjectURL(new Blob([s.isi], { type: 'text/plain' }))
    a.download = `surat-${k.nomor_pesanan ?? 'pph'}.txt`
    a.click()
    URL.revokeObjectURL(a.href)
  }

  return (
    <>
      <section aria-label="Surat" className="surat">
        <h2>Surat keberatan</h2>
        <p className="bantu">Versi {s.versi}</p>
        {s.kiriman && (
          <p className="kabar">
            {s.kiriman.cara === 'sendiri' ? 'Kamu tandai terkirim' : 'Terkirim ke platform tiruan'} pada{' '}
            {tulisTanggal(s.kiriman.tanggal)}. Batas tanggapan {tulisTanggal(s.kiriman.batas_tanggapan)}.
          </p>
        )}
        {/* Yang sudah disetujui dikunci: draf di layar tidak boleh beda dari yang akan dikirim. */}
        {baru ? (
          <div className="kertas">
            <p>{kepala}</p>
            <label>
              Isi surat (bisa diubah)
              <textarea rows={6} maxLength={4000} value={narasi} onChange={(e) => setNarasi(e.target.value)} />
            </label>
            {berubah && (
              <button type="button" aria-disabled={sibuk} onClick={() => !sibuk && simpan()}>
                Simpan sebagai versi baru
              </button>
            )}
            <p>{ekor}</p>
          </div>
        ) : (
          <p className="kertas">{s.isi}</p>
        )}
      </section>

      {baru && (
        <section aria-label="Ringkasan izin" className="izin">
          <dl>
            <dt>Kamu menagih</dt>
            <dd>
              <Rupiah nilai={s.nominal} />
            </dd>
            <dt>Kepada</dt>
            <dd>{kepada}</dd>
            <dt>Buktinya</dt>
            <dd>
              <blockquote ref={kutipan} className={lengkap ? undefined : 'potong'}>
                {buktiUtama(ekor)}
              </blockquote>
              {(terpotong || lengkap) && (
                <button type="button" className="tautan" aria-expanded={lengkap} onClick={() => setLengkap(!lengkap)}>
                  {lengkap ? 'ringkas' : 'lihat lengkap'}
                </button>
              )}
            </dd>
          </dl>
          <p id="akibat">
            {sendiri
              ? 'Aplikasi tidak mengirim apa pun. Salin surat ini, kirim lewat kanal Shopee, lalu tandai terkirim.'
              : `Yang akan terjadi: surat ini dikirim ke platform tiruan. Batas tanggapan 14 hari kerja: ${tulisTanggal(s.batas_tanggapan)}.`}
          </p>
          {berubah && <p className="peringatan">Simpan dulu perubahanmu sebagai versi baru.</p>}
          {peringatan}
          <div className="tombol">
            {sendiri ? (
              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  if (tertahan) return
                  kerja(async () => {
                    await api('POST', `/kasus/${k.id}/kirim-sendiri`, {
                      surat_id: s.id,
                      sidik: s.sidik,
                      tanggal: dikirim,
                    }).catch((g: GalatApi) => {
                      if (g.kode !== 'masukan_salah') throw g
                      throw new GalatApi(
                        g.kode,
                        'Tanggal tidak diterima: pilih hari ini atau sebelumnya, tetapi tidak boleh sebelum surat ini disusun atau sebelum kiriman terakhir.',
                      )
                    })
                    return 'Ditandai terkirim.'
                  })
                }}
              >
                <label>
                  Tanggal kamu mengirim
                  <input type="date" required max={hariIni} value={dikirim} onChange={(e) => setDikirim(e.target.value)} />
                </label>
                <button className="utama" aria-disabled={tertahan}>
                  Tandai terkirim
                </button>
              </form>
            ) : (
              <button
                type="button"
                className="utama"
                aria-describedby="akibat"
                aria-disabled={tertahan}
                onClick={() => !tertahan && setujui(s)}
              >
                Setujui dan kirim
              </button>
            )}
            <button type="button" aria-disabled={berubah} onClick={() => !berubah && salin()}>
              Salin
            </button>
            <button type="button" aria-disabled={berubah} onClick={() => !berubah && unduh()}>
              Unduh
            </button>
            <button type="button" aria-disabled={sibuk} onClick={() => !sibuk && jangan()}>
              Jangan tagih
            </button>
          </div>
        </section>
      )}
    </>
  )
}
