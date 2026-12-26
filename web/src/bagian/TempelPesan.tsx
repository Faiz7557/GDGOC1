import { useEffect, useState, type FormEvent, type ReactNode } from 'react'
import { api, GalatApi } from '../api'
import type { Kerja } from '../halaman/Data'
import type { Keputusan, Pesan, Ringkasan } from '../tipe'
import { tulisTanggal } from './DaftarKasus'
import { Rupiah } from './Rupiah'

const ARTI: Record<string, string> = {
  banding_disetujui: 'Banding disetujui',
  banding_ditolak: 'Banding ditolak',
  klaim_disetujui: 'Klaim disetujui',
  klaim_ditolak: 'Klaim ditolak',
  keberatan_disetujui: 'Keberatan disetujui',
  keberatan_ditolak: 'Keberatan ditolak',
  minta_bukti: 'Platform minta bukti',
  bukan_keputusan: 'Bukan keputusan',
  tidak_jelas: 'Belum jelas',
}

const MAKS_FOTO = 1024 * 1024

/** Digambar ulang lewat canvas, jadi EXIF (termasuk lokasi foto) tidak ikut terkirim. */
async function perkecil(berkas: File) {
  const rusak = new GalatApi('masukan_salah', 'Gambar ini tidak bisa dibuka. Pakai JPG atau PNG, atau tempel teksnya.')
  const asli = await createImageBitmap(berkas).catch(() => {
    throw rusak
  })
  const kanvas = document.createElement('canvas')
  const x = kanvas.getContext('2d')!
  for (let sisi = 2000; ; sisi *= 0.8) {
    const skala = Math.min(1, sisi / Math.max(asli.width, asli.height))
    kanvas.width = Math.max(1, Math.round(asli.width * skala))
    kanvas.height = Math.max(1, Math.round(asli.height * skala))
    // JPEG tidak punya transparansi; tanpa ini PNG transparan menjadi hitam.
    x.fillStyle = '#fff'
    x.fillRect(0, 0, kanvas.width, kanvas.height)
    x.drawImage(asli, 0, 0, kanvas.width, kanvas.height)
    const hasil = await new Promise<Blob | null>((r) => kanvas.toBlob(r, 'image/jpeg', 0.85))
    if (!hasil) throw rusak
    if (hasil.size <= MAKS_FOTO) return hasil
  }
}

const isian = (e: FormEvent<HTMLFormElement>) => {
  e.preventDefault()
  const data = new FormData(e.currentTarget)
  return (nama: string) => String(data.get(nama) ?? '').trim()
}

type Aksi = { sibuk: boolean; kerja: Kerja }
type Props = Aksi & { data: Ringkasan; pesan?: Pesan[]; galat: ReactNode }

export function TempelPesan({ data, pesan, sibuk, kerja, galat }: Props) {
  const [teks, setTeks] = useState('')
  const [tanggal, setTanggal] = useState(data.hari_ini)
  const [pratinjau, setPratinjau] = useState<{ id: string; url: string } | null>(null)

  useEffect(() => () => {
    if (pratinjau) URL.revokeObjectURL(pratinjau.url)
  }, [pratinjau])

  async function simpan(e: FormEvent) {
    e.preventDefault()
    if (await kerja('pesan', () => api('POST', '/pesan', { teks, tanggal }))) setTeks('')
  }

  const bacaGambar = (berkas: File) =>
    kerja('pesan', async () => {
      if (!tanggal) throw new GalatApi('masukan_salah', 'Isi tanggal pesan dulu.')
      const kecil = await perkecil(berkas)
      const badan = new FormData()
      badan.append('berkas', kecil, 'gambar.jpg')
      badan.append('tanggal', tanggal)
      const { id } = await api<{ id: string }>('POST', '/pesan/gambar', badan)
      setPratinjau({ id, url: URL.createObjectURL(kecil) })
    })

  return (
    <section aria-label="Pesan">
      <h2>Pesan</h2>
      <div className="kotak">
        <p className="peringatan" id="privasi">
          Pesan yang ambigu dan gambar dibaca AI Gemini dari Google, paket gratis. Google boleh memakainya untuk
          memperbaiki produknya. Jangan tempel data pribadi pembeli.
        </p>
        <label>
          Tanggal pesan
          <input
            type="date"
            form="tempel"
            required
            max={data.hari_ini}
            value={tanggal}
            onChange={(e) => setTanggal(e.target.value)}
          />
        </label>
        <p className="bantu">Tanggal saat pesan diterima. Tidak bisa diubah sesudah disimpan.</p>
        <form id="tempel" onSubmit={simpan}>
          <label>
            Teks pesan
            <textarea
              rows={4}
              required
              maxLength={20000}
              aria-describedby="privasi"
              value={teks}
              onChange={(e) => setTeks(e.target.value)}
            />
          </label>
          <button className="utama" aria-disabled={sibuk}>
            Simpan pesan
          </button>
        </form>
        {data.mode_ai ? (
          <label>
            Gambar pesan
            <input
              type="file"
              accept="image/*"
              aria-describedby="privasi"
              onChange={(e) => {
                const berkas = e.target.files![0]
                e.target.value = ''
                if (berkas) bacaGambar(berkas)
              }}
            />
          </label>
        ) : (
          <p className="bantu">Dalam mode tanpa AI, gambar tidak bisa dibaca. Salin teks pesannya, lalu tempel di atas.</p>
        )}
      </div>
      {galat}
      {pesan?.length === 0 && <p className="bantu">Belum ada pesan.</p>}
      {!!pesan?.length && (
        <ul role="list">
          {pesan.map((p) => (
            <li key={p.id} className="pesan">
              <p className="rinci">
                <span>{tulisTanggal(p.tanggal)}</span>
                {p.asal === 'gambar' && <span>Dari gambar</span>}
              </p>
              {pratinjau?.id === p.id && <img src={pratinjau.url} alt="Gambar pesan yang dibaca" />}
              {p.dibenarkan ? (
                <>
                  <p className="kutipan">{p.teks}</p>
                  {p.keputusan.map((k) => (
                    <Arti key={k.id} k={k} sibuk={sibuk} kerja={kerja} />
                  ))}
                  {!p.keputusan.length && (
                    <p className="rinci">
                      {p.dibaca ? 'Tidak ada keputusan di pesan ini.' : 'Belum dibaca AI. Dibaca saat laporan diperiksa.'}
                    </p>
                  )}
                </>
              ) : (
                <Benarkan p={p} sibuk={sibuk} kerja={kerja} />
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

function Benarkan({ p, sibuk, kerja }: Aksi & { p: Pesan }) {
  return (
    <form
      onSubmit={(e) => {
        const teks = isian(e)('teks')
        kerja('pesan', () => api('POST', `/pesan/${p.id}/benarkan`, { teks }))
      }}
    >
      <p className="peringatan">Belum dipakai sampai kamu benarkan.</p>
      <label>
        Teks hasil baca
        <textarea name="teks" rows={4} required maxLength={20000} defaultValue={p.teks} />
      </label>
      <button className="utama" aria-disabled={sibuk}>
        Sudah benar, pakai teks ini
      </button>
    </form>
  )
}

function Arti({ k, sibuk, kerja }: Aksi & { k: Keputusan }) {
  const nomor = k.nomor_pesanan === '?' ? '' : k.nomor_pesanan

  function simpan(e: FormEvent<HTMLFormElement>) {
    const ambil = isian(e)
    const nominal = Number(ambil('nominal').replaceAll('.', ''))
    const baru = ambil('nomor')
    kerja('pesan', () =>
      api('POST', `/keputusan/${k.id}/koreksi`, {
        jenis: ambil('jenis'),
        nominal: nominal || null,
        nomor_pesanan: baru && baru !== nomor ? baru : null,
      }),
    )
  }

  return (
    <div>
      <p className="arti">
        <strong>{nomor || 'Nomor pesanan belum diketahui'}</strong>
        <span>{ARTI[k.jenis]}</span>
        {k.nominal !== null && <Rupiah nilai={k.nominal} />}
        {k.dibaca_oleh === 'penjual' && <span>dikoreksi kamu</span>}
      </p>
      <details>
        <summary>Koreksi arti {nomor}</summary>
        <form onSubmit={simpan}>
          <label>
            Arti pesan
            <select name="jenis" defaultValue={k.jenis}>
              {Object.entries(ARTI).map(([nilai, label]) => (
                <option key={nilai} value={nilai}>
                  {label}
                </option>
              ))}
            </select>
          </label>
          <label>
            Nomor pesanan
            <input name="nomor" defaultValue={nomor} />
          </label>
          <label>
            Rupiah disetujui (boleh kosong)
            <input name="nominal" inputMode="numeric" pattern="[0-9.]*" />
          </label>
          <button aria-disabled={sibuk}>Simpan arti</button>
        </form>
      </details>
    </div>
  )
}
