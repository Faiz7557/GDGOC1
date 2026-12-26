import { expect, test } from '@playwright/test'
import { alir } from '../src/alir'

const asli = globalThis.fetch
test.afterEach(() => {
  globalThis.fetch = asli
})

/** Tiap isi: satu badan SSE; `null`: sambungan gagal. */
function tiru(...isi: (string | null)[]) {
  const panggilan: number[] = []
  globalThis.fetch = async () => {
    panggilan.push(Date.now())
    const badan = isi.shift()
    if (badan == null) throw new TypeError('putus')
    return new Response(badan)
  }
  return panggilan
}
const ev = (nama: string, data: object = {}) => `event: ${nama}\ndata: ${JSON.stringify(data)}\n\n`
const jalankan = async (sinyal?: AbortSignal) => {
  const diterima: string[] = []
  const hasil = await alir('j', (nama) => diterima.push(nama), sinyal)
  return { hasil, diterima }
}

test('menunggu sesuai `tunggu` sebelum menyambung lagi', async () => {
  const panggilan = tiru(ev('lanjut', { tunggu: 1 }), ev('selesai'))
  expect(await jalankan()).toEqual({ hasil: 'selesai', diterima: ['lanjut', 'selesai'] })
  expect(panggilan[1] - panggilan[0]).toBeGreaterThanOrEqual(900)
})

test('putus di tengah menyambung lagi', async () => {
  tiru(`${ev('langkah')}event: lang`, null, ev('selesai'))
  expect(await jalankan()).toEqual({ hasil: 'selesai', diterima: ['langkah', 'selesai'] })
})

test('galat server menghentikan aliran', async () => {
  const panggilan = tiru(ev('galat', { kode: 'gangguan', pesan: 'x' }))
  expect(await jalankan()).toEqual({ hasil: 'galat', diterima: ['galat'] })
  expect(panggilan).toHaveLength(1)
})

test('tiga kali sambung ulang gagal: putus', async () => {
  const panggilan = tiru()
  expect((await jalankan()).hasil).toBe('putus')
  expect(panggilan).toHaveLength(4)
})

test('sinyal menghentikan jeda dan tidak memanggil lagi', async () => {
  const panggilan = tiru(ev('lanjut', { tunggu: 20 }))
  const henti = new AbortController()
  setTimeout(() => henti.abort(), 100)
  expect((await jalankan(henti.signal)).hasil).toBe('putus')
  expect(panggilan).toHaveLength(1)
})
