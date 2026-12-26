import { GalatApi } from './api'

export type HasilAlir = 'selesai' | 'galat' | 'putus'

const JEDA = [1, 2, 4]

const tidur = (detik: number, sinyal?: AbortSignal) =>
  new Promise<void>((lanjut) => {
    const t = setTimeout(lanjut, detik * 1000)
    sinyal?.addEventListener('abort', () => {
      clearTimeout(t)
      lanjut()
    })
  })

/**
 * Menjalankan satu `jalan` sampai server menyatakan selesai atau galat. `putus`: tiga kali sambung ulang gagal,
 * atau dibatalkan lewat `sinyal`; pemanggil menawarkan tombol "Lanjutkan".
 */
export async function alir(
  jalanId: string,
  saatEvent: (nama: string, data: any) => void,
  sinyal?: AbortSignal,
  saatSambung?: () => void,
): Promise<HasilAlir> {
  let gagal = 0
  while (!sinyal?.aborted) {
    let tunggu: number | undefined
    try {
      const balasan = await fetch(`/api/jalan/${jalanId}/lanjut`, { method: 'POST', cache: 'no-store', signal: sinyal })
      if (!balasan.ok) {
        const isi = await balasan.json().catch(() => null)
        const galat = new GalatApi(isi?.kode ?? 'gangguan', isi?.pesan ?? 'Ada gangguan. Coba lagi.')
        if (galat.kode === 'ruang_dihapus') throw galat
        // Aliran sebelumnya masih memegang giliran sebentar, atau server sedang terganggu: coba lagi.
        if (galat.kode !== 'agen_sedang_jalan' && balasan.status < 500) {
          saatEvent('galat', galat)
          return 'galat'
        }
      } else {
        const pembaca = balasan.body!.pipeThrough(new TextDecoderStream()).getReader()
        let sisa = ''
        while (tunggu === undefined) {
          const { value, done } = await pembaca.read()
          if (done) break
          const blok = (sisa + value).split('\n\n')
          sisa = blok.pop()!
          for (const b of blok) {
            const nama = /^event: ?(.*)$/m.exec(b)?.[1]
            if (!nama) continue
            const data = JSON.parse(/^data: ?(.*)$/m.exec(b)![1])
            if (gagal) saatSambung?.()
            gagal = 0
            saatEvent(nama, data)
            if (nama === 'selesai' || nama === 'galat') return nama
            if (nama === 'lanjut') tunggu = data.tunggu ?? 0
          }
        }
      }
    } catch (g) {
      if (g instanceof GalatApi) throw g
    }
    if (tunggu !== undefined) await tidur(tunggu, sinyal)
    else if (gagal < JEDA.length) await tidur(JEDA[gagal++], sinyal)
    else break
  }
  return 'putus'
}
