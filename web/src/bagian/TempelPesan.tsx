import { useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react'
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
// Dibatasi luasnya, bukan sisinya: tangkapan chat yang panjang harus tetap terbaca.
const MAKS_LUAS = 8_000_000

/** Digambar ulang lewat canvas, jadi EXIF (termasuk lokasi foto) tidak ikut terkirim. */
export async function perkecil(berkas: File) {
  const rusak = new GalatApi('masukan_salah', 'Gambar ini tidak bisa dibuka. Pakai JPG atau PNG, atau tempel teksnya.')
  const asli = await createImageBitmap(berkas).catch(() => {
    throw rusak
  })
  const kanvas = document.createElement('canvas')
  const x = kanvas.getContext('2d')!
  for (let skala = Math.min(1, Math.sqrt(MAKS_LUAS / (asli.width * asli.height))); ; skala *= 0.8) {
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
type Peringatan = (kotak: string) => ReactNode
type Props = Aksi & { data: Ringkasan; pesan?: Pesan[]; peringatan: Peringatan }

export function TempelPesan({ data, pesan, sibuk, kerja, peringatan }: Props) {
  const [teks, setTeks] = useState('')
  const [tanggal, setTanggal] = useState(data.hari_ini)
  const [gambar, setGambar] = useState<File | null>(null)
  const isianTanggal = useRef<HTMLInputElement>(null)
  const isianGambar = useRef<HTMLInputElement>(null)
  const pratinjau = useRef<Record<string, string>>({})

  useEffect(() => () => Object.values(pratinjau.current).forEach(URL.revokeObjectURL), [])

  async function simpan(e: FormEvent) {
    e.preventDefault()
    const berhasil = await kerja('pesan', async () => {
      await api('POST', '/pesan', { teks, tanggal })
      return { kabar: 'Pesan disimpan.' }
    })
    if (!berhasil) return
    setTeks('')
    // Tanggal lama yang tertinggal akan menempel pada pesan berikutnya dan tidak bisa diubah lagi.
    setTanggal(data.hari_ini)
  }

  async function bacaGambar() {
    if (!gambar || !isianTanggal.current!.reportValidity()) return
    const berhasil = await kerja('pesan', async () => {
      const kecil = await perkecil(gambar)
      const badan = new FormData()
      badan.append('berkas', kecil, 'gambar.jpg')
      badan.append('tanggal', tanggal)
      const { id } = await api<{ id: string }>('POST', '/pesan/gambar', badan)
      pratinjau.current[id] = URL.createObjectURL(kecil)
      return { kabar: 'Gambar sudah dibaca. Periksa teksnya.', fokus: `pesan-${id}` }
    })
    if (!berhasil) return
    setGambar(null)
    isianGambar.current!.value = ''
    setTanggal(data.hari_ini)
  }

  return (
    <section aria-label="Pesan">
      <h2>Pesan</h2>
      <div className="kotak">
        <p className="peringatan" id="privasi">
          {data.mode_ai &&
            'Semua pesan, gambar, dan rincian pesanan yang diperiksa dibaca Gemini dari Google, paket gratis. Google boleh memakainya untuk memperbaiki produknya. '}
          Jangan tempel data pribadi pembeli.
        </p>
        <label>
          Tanggal pesan
          <input
            ref={isianTanggal}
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
          {data.mode_ai && (
            <>
              <label>
                Gambar pesan
                <input
                  ref={isianGambar}
                  type="file"
                  accept="image/*"
                  aria-describedby="privasi"
                  aria-disabled={sibuk}
                  onClick={(e) => sibuk && e.preventDefault()}
                  onChange={(e) => setGambar(e.target.files![0] ?? null)}
                />
              </label>
              {gambar && (
                <button type="button" aria-disabled={sibuk} onClick={bacaGambar}>
                  Baca gambar
                </button>
              )}
            </>
          )}
        </form>
        {!data.mode_ai && (
          <p className="bantu">Dalam mode tanpa AI, gambar tidak bisa dibaca. Salin teks pesannya, lalu tempel di atas.</p>
        )}
      </div>
      {peringatan('pesan')}
      {pesan?.length === 0 && <p className="bantu">Belum ada pesan.</p>}
      {!!pesan?.length && (
        <ul role="list">
          {pesan.map((p) => (
            <li key={p.id} id={`pesan-${p.id}`} tabIndex={-1} className="pesan">
              <p className="rinci">
                <span>{tulisTanggal(p.tanggal)}</span>
                {p.asal === 'gambar' && <span>Dari gambar</span>}
              </p>
              {pratinjau.current[p.id] && <img src={pratinjau.current[p.id]} alt="Gambar pesan yang dibaca" />}
              {p.dibenarkan ? (
                <>
                  <p className="kutipan">{p.teks}</p>
                  {p.keputusan.map((k) => (
                    <Arti key={k.id} p={p} k={k} sibuk={sibuk} kerja={kerja} />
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
              {peringatan(p.id)}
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
        kerja(p.id, async () => {
          await api('POST', `/pesan/${p.id}/benarkan`, { teks })
          return { kabar: 'Teks dipakai.', fokus: `pesan-${p.id}` }
        })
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

function Arti({ p, k, sibuk, kerja }: Aksi & { p: Pesan; k: Keputusan }) {
  const nomor = k.nomor_pesanan === '?' ? '' : k.nomor_pesanan
  const [jenis, setJenis] = useState(k.jenis)
  // Sama dengan server: putusan dan permintaan bukti harus menempel ke satu pesanan.
  const perluNomor = !nomor && jenis !== 'bukan_keputusan' && jenis !== 'tidak_jelas'

  function simpan(e: FormEvent<HTMLFormElement>) {
    const ambil = isian(e)
    const nominal = Number(ambil('nominal').replaceAll('.', ''))
    const baru = ambil('nomor')
    kerja(p.id, async () => {
      const nomorBaru = baru && baru !== nomor ? baru : null
      try {
        await api('POST', `/keputusan/${k.id}/koreksi`, {
          jenis: ambil('jenis'),
          nominal: nominal || null,
          nomor_pesanan: nomorBaru,
        })
      } catch (g) {
        // `masukan_salah` juga berarti angka di luar batas; baru pasti soal nomor bila angkanya wajar.
        if ((g as GalatApi).kode !== 'masukan_salah' || !nomorBaru || nominal > 1e12) throw g
        throw new GalatApi('masukan_salah', 'Nomor pesanan tidak ada di laporanmu.')
      }
      return { kabar: 'Arti disimpan.', fokus: `pesan-${p.id}` }
    })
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
            <select name="jenis" value={jenis} onChange={(e) => setJenis(e.target.value)}>
              {Object.entries(ARTI).map(([nilai, label]) => (
                <option key={nilai} value={nilai}>
                  {label}
                </option>
              ))}
            </select>
          </label>
          <label>
            Nomor pesanan
            <input name="nomor" required={perluNomor} defaultValue={nomor} />
          </label>
          <label>
            Rupiah disetujui (kosong = tidak diubah)
            <input name="nominal" inputMode="numeric" pattern="[0-9.]*" />
          </label>
          <button aria-disabled={sibuk}>Simpan arti</button>
        </form>
      </details>
    </div>
  )
}
