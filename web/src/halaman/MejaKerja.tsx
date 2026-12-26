import { useRef, useState } from 'react'
import { DaftarKasus, tulisTanggal } from '../bagian/DaftarKasus'
import { Rupiah } from '../bagian/Rupiah'
import { MEREK } from '../merek'
import type { Ringkasan } from '../tipe'

type Props = { data: Ringkasan; sibuk: boolean; ulang: () => void; hapus: () => void }

export function MejaKerja({ data, sibuk, ulang, hapus }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const menu = useRef<HTMLDetailsElement>(null)
  const [pesan, setPesan] = useState('')
  const tutupMenu = () => {
    menu.current!.open = false
    menu.current!.querySelector('summary')!.focus()
  }
  const { angka, kasus } = data
  const contoh = data.mode === 'contoh'
  const belumDiperiksa = data.mode_ai && !kasus.length && !data.jalan && data.jumlah_pesanan > 0
  const tidakAda = !belumDiperiksa && data.jumlah_pesanan > 0 && kasus.every((k) => k.status === 'tidak_ditagih')

  return (
    <>
      <header>
        <p className="merek">{MEREK}</p>
        <p>
          {contoh ? 'Toko contoh' : 'Datamu'}, {tulisTanggal(data.hari_ini)}
          {!data.mode_ai && <span className="tanda">Mode tanpa AI</span>}
        </p>
        <details className="menu" ref={menu}>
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
            <button type="button" onClick={() => dialog.current?.showModal()}>
              Hapus semua data
            </button>
          </div>
        </details>
      </header>

      <main>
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

        {!data.jumlah_pesanan && !kasus.length && (
          <p className="kosong">Belum ada laporan. Halaman unggah belum tersedia di versi ini.</p>
        )}
        {belumDiperiksa && (
          <div className="kosong">
            <p>{data.jumlah_pesanan} pesanan sudah masuk, belum diperiksa.</p>
            <p>Langkah berikutnya: periksa laporan supaya potongan yang salah muncul di sini.</p>
            {/* Pengikat aliran langkah agen belum ada (tugas 15). */}
            <button type="button" className="utama" onClick={() => setPesan('Pemeriksaan AI belum tersedia di versi ini.')}>
              Periksa laporan
            </button>
            <p role="status">{pesan}</p>
          </div>
        )}
        {tidakAda && <p className="kosong">Tidak ada yang perlu ditagih dari {data.jumlah_pesanan} pesanan.</p>}

        <DaftarKasus kasus={kasus} hariIni={data.hari_ini} />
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
