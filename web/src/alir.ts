import { GalatApi } from './api'

export type HasilAlir = 'selesai' | 'galat' | 'putus' | 'sibuk'

const JEDA = [1, 2, 4]
/** Giliran server berumur 90 detik; sesudah diputus, pemegang lama masih bisa memegangnya selama itu. */
const MAKS_ANTRE = 30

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
 * atau dibatalkan lewat `sinyal`. `sibuk`: giliran tidak lepas juga. Pemanggil menawarkan tombol "Lanjutkan".
 * Langkah yang tersimpan saat sambungan hilang tidak dikirim ulang, jadi pemanggil membaca riwayatnya.
 */
export async function alir(
  jalanId: string,
  saatEvent: (nama: string, data: any) => void,
  sinyal?: AbortSignal,
  saatKabar?: (kabar: 'sibuk' | 'sambung') => void,
): Promise<HasilAlir> {
  let gagal = 0
  let antre = 0
  while (!sinyal?.aborted) {
    let tunggu: number | undefined
    let sibuk = false
    try {
      const balasan = await fetch(`/api/jalan/${jalanId}/lanjut`, { method: 'POST', cache: 'no-store', signal: sinyal })
      if (!balasan.ok) {
        const isi = await balasan.json().catch(() => null)
        const galat = new GalatApi(isi?.kode ?? 'gangguan', isi?.pesan ?? 'Ada gangguan. Coba lagi.')
        if (galat.kode === 'ruang_dihapus') throw galat
        // Aliran sebelumnya masih memegang giliran, atau server sedang terganggu: coba lagi.
        sibuk = galat.kode === 'agen_sedang_jalan'
        if (!sibuk && balasan.status < 500) {
          saatEvent('galat', galat)
          return 'galat'
        }
      } else {
        const pembaca = balasan.body!.pipeThrough(new TextDecoderStream()).getReader()
        let sisa = ''
        while (tunggu === undefined && !sibuk) {
          const { value, done } = await pembaca.read()
          if (done) break
          const blok = (sisa + value).split('\n\n')
          sisa = blok.pop()!
          for (const b of blok) {
            const nama = /^event: ?(.*)$/m.exec(b)?.[1]
            if (!nama) continue
            const data = JSON.parse(/^data: ?(.*)$/m.exec(b)![1])
            if (nama === 'galat' && data.kode === 'agen_sedang_jalan') {
              sibuk = true
              break
            }
            if (gagal || antre) saatKabar?.('sambung')
            gagal = antre = 0
            saatEvent(nama, data)
            if (nama === 'selesai' || nama === 'galat') return nama
            if (nama === 'lanjut') tunggu = data.tunggu ?? 0
          }
        }
      }
    } catch (g) {
      if (g instanceof GalatApi) throw g
    }
    if (sibuk) {
      if (antre++ >= MAKS_ANTRE) return 'sibuk'
      saatKabar?.('sibuk')
      await tidur(3, sinyal)
    } else if (tunggu !== undefined) await tidur(tunggu, sinyal)
    else if (gagal < JEDA.length) await tidur(JEDA[gagal++], sinyal)
    else break
  }
  return 'putus'
}
