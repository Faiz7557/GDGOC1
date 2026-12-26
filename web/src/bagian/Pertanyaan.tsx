import type { FormEvent, ReactNode } from 'react'
import { api } from '../api'
import type { Detail } from '../tipe'
import { tulisTanggal } from './DaftarKasus'
import type { Aksi } from './Surat'
import { perkecil } from './TempelPesan'

type Props = Aksi & { k: Detail; hariIni: string; modeAi: boolean; peringatan: ReactNode; tutup: () => void }

export function Pertanyaan({ k, hariIni, modeAi, sibuk, kerja, peringatan, tutup }: Props) {
  const p = k.pertanyaan!
  const jawab = (badan: object) => !sibuk && kerja(async () => void (await api('POST', `/kasus/${k.id}/jawab`, badan)))

  // `klaim_*` dan `banding_*` mengikuti jenis kasus; sesudah surat terkirim yang dinilai keberatannya.
  const pokok = k.surat?.kiriman ? 'keberatan' : k.jenis === 'klaim_belum_cair' ? 'klaim' : 'banding'
  const koreksi = (id: string, jenis: string, nominal: number | null) =>
    !sibuk &&
    kerja(async () => {
      await api('POST', `/keputusan/${id}/koreksi`, { jenis, nominal, nomor_pesanan: null })
    })
  const disetujui = [...k.bukti].reverse().find((b) => b.arti?.endsWith('_disetujui'))

  const pilihBerkas = (label: string, accept: string, kirim: (b: File) => Promise<string | void>) => (
    <label>
      {label}
      <input
        type="file"
        accept={accept}
        aria-disabled={sibuk}
        onClick={(e) => sibuk && e.preventDefault()}
        onChange={(e) => {
          const berkas = e.target.files![0]
          e.target.value = ''
          if (berkas) kerja(() => kirim(berkas))
        }}
      />
    </label>
  )
  const foto = (label: string, jenis: string) =>
    pilihBerkas(label, 'image/*', async (b) => {
      const badan = new FormData()
      badan.append('jenis', jenis)
      badan.append('berkas', await perkecil(b), 'foto.jpg')
      await api('POST', `/kasus/${k.id}/foto`, badan)
    })
  const laporan = () =>
    pilihBerkas('Berkas laporan (.xlsx)', '.xlsx', (b) => {
      const badan = new FormData()
      badan.append('berkas', b)
      return api<{ peringatan: { pesan: string }[] }>('POST', '/laporan', badan).then((b) =>
        b.peringatan.map((p) => p.pesan).join(' '),
      )
    })

  function kirimPesan(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    if (sibuk) return
    const isi = Object.fromEntries(new FormData(e.currentTarget))
    kerja(async () => {
      await api('POST', '/pesan', isi)
      return modeAi ? 'Pesan disimpan. Dibaca saat laporan diperiksa.' : 'Pesan disimpan.'
    })
  }

  function cara() {
    switch (p.cara) {
      case 'tempel_pesan':
        return (
          <form onSubmit={kirimPesan}>
            <p className="bantu">
              {modeAi &&
                'Semua pesan, gambar, dan rincian pesanan yang diperiksa dibaca Gemini dari Google, paket gratis. Google boleh memakainya untuk memperbaiki produknya. '}
              Jangan tempel data pribadi pembeli.
            </p>
            <label>
              Tanggal pesan
              <input name="tanggal" type="date" required max={hariIni} defaultValue={hariIni} />
            </label>
            <label>
              Teks pesan
              <textarea name="teks" rows={4} required maxLength={20000} />
            </label>
            <button className="utama" aria-disabled={sibuk}>
              Simpan pesan
            </button>
          </form>
        )
      case 'pilih_arti':
      case 'pilih_arti_balasan':
        return (
          <div className="tombol">
            {[
              ['Disetujui', `${pokok}_disetujui`],
              ['Ditolak', `${pokok}_ditolak`],
              ['Bukan keputusan', 'bukan_keputusan'],
            ].map(([label, jenis]) => (
              <button
                key={jenis}
                type="button"
                aria-disabled={sibuk}
                onClick={() => koreksi(p.keputusan_id!, jenis, null)}
              >
                {label}
              </button>
            ))}
          </div>
        )
      case 'pilih_kasus':
        return (
          <div className="tombol">
            {[
              ['Untuk tagihan ini', true],
              ['Bukan untuk tagihan ini', false],
            ].map(([label, ini]) => (
              <button
                key={String(ini)}
                type="button"
                aria-disabled={sibuk}
                onClick={() => jawab({ balasan_ini: ini, keputusan_id: p.keputusan_id })}
              >
                {label}
              </button>
            ))}
          </div>
        )
      case 'isi_angka': {
        const id = p.keputusan_id ?? disetujui?.keputusan_id
        if (!id)
          return (
            <p>
              Pesan persetujuannya tidak ditemukan. Koreksi arti pesannya di halaman <a href="#data">Data</a>.
            </p>
          )
        return (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              const angka = String(new FormData(e.currentTarget).get('nominal')).replaceAll('.', '')
              koreksi(id, disetujui?.arti ?? `${pokok}_disetujui`, Number(angka))
            }}
          >
            <label>
              Rupiah yang disetujui
              <input name="nominal" inputMode="numeric" pattern="[0-9.]*" required />
            </label>
            <button className="utama" aria-disabled={sibuk}>
              Simpan angka
            </button>
          </form>
        )
      }
      case 'unggah_foto':
        return foto('Foto paket di atas timbangan', 'foto_timbangan')
      case 'unggah_laporan':
        return laporan()
      case 'unggah_laporan_atau_belum_masuk':
        return (
          <>
            {laporan()}
            <button type="button" aria-disabled={sibuk} onClick={() => jawab({ belum_masuk: true })}>
              Uangnya belum masuk
            </button>
          </>
        )
      case 'ya_tidak':
        return (
          <div className="tombol">
            <button type="button" aria-disabled={sibuk} onClick={() => jawab({ tetap_ajukan: true })}>
              Ya, tetap ajukan
            </button>
            <button type="button" aria-disabled={sibuk} onClick={() => jawab({ tetap_ajukan: false })}>
              Tidak, tutup kasus
            </button>
          </div>
        )
      case 'angka_benar_atau_tutup':
        return (
          <div className="tombol">
            <button type="button" aria-disabled={sibuk} onClick={() => jawab({ angka_benar: true })}>
              Angkanya benar
            </button>
            <button type="button" aria-disabled={sibuk} onClick={() => !sibuk && tutup()}>
              Tutup kasus
            </button>
          </div>
        )
      default: {
        const ada = k.bukti.some((b) => b.jenis === 'foto')
        return (
          <>
            {foto('Foto bukti', 'lainnya')}
            <button
              type="button"
              className="utama"
              aria-disabled={sibuk || !ada}
              onClick={() => ada && jawab({ bukti_dilampirkan: true })}
            >
              Sudah saya lampirkan
            </button>
          </>
        )
      }
    }
  }

  return (
    <section aria-label="Pertanyaan" className="tanya">
      <h2>{p.teks}</h2>
      {p.kutipan && (
        <figure>
          <blockquote>{p.kutipan}</blockquote>
          <figcaption className="bantu">Pesan {tulisTanggal(p.tanggal!)}</figcaption>
        </figure>
      )}
      {k.catatan && <p className="catatan-agen">Catatan AI: {k.catatan}</p>}
      {peringatan}
      {cara()}
    </section>
  )
}
