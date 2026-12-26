import { useEffect, useRef, useState } from 'react'
import { DaftarKasus, tulisTanggal } from '../bagian/DaftarKasus'
import { JejakAgen } from '../bagian/JejakAgen'
import { Rupiah } from '../bagian/Rupiah'
import { Simulasi } from '../bagian/Simulasi'
import type { GalatApi } from '../api'
import { MEREK } from '../merek'
import type { Ringkasan } from '../tipe'

type Props = {
  data: Ringkasan
  sibuk: boolean
  ulang: () => void
  hapus: () => void
  jalankan: (kerja: () => Promise<void>) => void
  muatUlang: () => Promise<void>
  gagal: (g: GalatApi) => void
}

export function MejaKerja({ data, sibuk, ulang, hapus, jalankan, muatUlang, gagal }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const menu = useRef<HTMLDetailsElement>(null)
  const [pesan, setPesan] = useState('')
  const tutupMenu = () => {
    menu.current!.open = false
    menu.current!.querySelector('summary')!.focus()
  }
  const { angka, kasus } = data
  const contoh = data.mode === 'contoh'
  // Mode AI: tanpa kasus baru berarti "tidak ada" setelah pemeriksaannya selesai.
  const belumTuntas = data.mode_ai && !kasus.length && data.jumlah_pesanan > 0 && data.jalan?.status !== 'selesai'
  const diperiksa = belumTuntas && data.jalan?.status === 'jalan'
  const belumDiperiksa = belumTuntas && !diperiksa
  const tidakAda = !belumTuntas && data.jumlah_pesanan > 0 && kasus.every((k) => k.status === 'tidak_ditagih')

  useEffect(() => {
    const diLuar = (e: PointerEvent) => {
      if (!menu.current!.contains(e.target as Node)) menu.current!.open = false
    }
    document.addEventListener('pointerdown', diLuar)
    return () => document.removeEventListener('pointerdown', diLuar)
  }, [])

  return (
    <>
      <header>
        <p className="merek">{MEREK}</p>
        <p>
          {contoh ? 'Toko contoh' : 'Datamu'}, {tulisTanggal(data.hari_ini)}
          {!data.mode_ai && <span className="tanda">Mode tanpa AI</span>}
        </p>
        <nav>
          <a href="#data">Data</a>
        </nav>
        <details className="menu" ref={menu} onKeyDown={(e) => e.key === 'Escape' && tutupMenu()}>
          <summary>Menu</summary>
          <div>
            {contoh && (
              <button type="button" onClick={() => {
                  tutupMenu()
                  ulang()
                }} aria-disabled={sibuk}>
                Ulang toko contoh
              </button>
            )}
            <button type="button" onClick={() => !sibuk && dialog.current?.showModal()} aria-disabled={sibuk}>
              Hapus semua data
            </button>
          </div>
        </details>
      </header>

      <main className="meja">
        <p role="status">{sibuk ? 'Memproses…' : pesan}</p>
        <h1 tabIndex={-1}>
          <span>Bisa ditagih sekarang</span>
          <span className="total" data-testid="bisa-ditagih">
            <Rupiah nilai={angka.bisa_ditagih} />
          </span>
        </h1>
        <dl>
          <div>
            <dt>Sedang ditagih</dt>
            <dd>
              <Rupiah nilai={angka.sedang_ditagih} />
            </dd>
          </div>
          <div>
            <dt>Kembali</dt>
            <dd>
              <Rupiah nilai={angka.kembali} />
            </dd>
          </div>
          <div>
            <dt>Butuh jawabanmu</dt>
            <dd>{angka.butuh_jawaban}</dd>
          </div>
        </dl>

        <div className="kolom">
          <JejakAgen
            data={data}
            tampil={data.jumlah_pesanan > 0 && (kasus.length > 0 || belumDiperiksa)}
            utama={belumDiperiksa}
            muatUlang={muatUlang}
            gagal={gagal}
          />
          <div>
            {!data.jumlah_pesanan && !kasus.length && (
              <p className="kosong">
                Belum ada laporan. <a href="#data">Unggah laporan di halaman Data.</a>
              </p>
            )}
            {belumDiperiksa && (
              <div className="kosong">
                <p>{data.jumlah_pesanan} pesanan sudah masuk, belum diperiksa.</p>
                <p>Langkah berikutnya: periksa laporan supaya potongan yang salah muncul di sini.</p>
              </div>
            )}
            {diperiksa && <p className="kosong">Sedang diperiksa. {data.jumlah_pesanan} pesanan sudah masuk.</p>}
            {tidakAda && <p className="kosong">Tidak ada yang perlu ditagih dari {data.jumlah_pesanan} pesanan.</p>}

            <DaftarKasus kasus={kasus} hariIni={data.hari_ini} />
            {contoh && (
              <Simulasi
                sibuk={sibuk}
                kerja={(aksi) =>
                  jalankan(async () => {
                    const kabar = await aksi()
                    await muatUlang()
                    setPesan(typeof kabar === 'string' ? kabar : '')
                  })
                }
              />
            )}
          </div>
        </div>
      </main>

      <dialog ref={dialog} aria-labelledby="judul-hapus" onClose={tutupMenu}>
        <h2 id="judul-hapus">Hapus semua data?</h2>
        <p>Laporan, pesan, dan kasus di sini hilang dan tidak bisa dikembalikan.</p>
        <form method="dialog">
          <button autoFocus>Batal</button>
          <button className="bahaya" onClick={hapus}>
            Hapus semua data
          </button>
        </form>
      </dialog>
    </>
  )
}
