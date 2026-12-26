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

const sibuk = () => new Response(JSON.stringify({ kode: 'agen_sedang_jalan', pesan: 'x' }), { status: 409 })

/** Jeda dicatat lalu dilewati, supaya batas 90 detik bisa diperiksa. */
async function tanpaJeda(balasan: () => Response) {
  const jeda: number[] = []
  const asliTunda = globalThis.setTimeout
  // Hanya jeda `alir` (kelipatan detik); timer lain milik pelari uji dibiarkan.
  globalThis.setTimeout = ((f: () => void, ms: number) =>
    [1000, 2000, 3000, 4000].includes(ms) ? (jeda.push(ms), asliTunda(f, 0)) : asliTunda(f, ms)) as typeof setTimeout
  globalThis.fetch = async () => balasan()
  const kabar: string[] = []
  const hasil = await alir('j', () => {}, undefined, (k) => kabar.push(k)).finally(() => (globalThis.setTimeout = asliTunda))
  return { hasil, jeda, kabar }
}

test('server masih memegang giliran: ditunggu tiap 3 detik, bukan dianggap putus', async () => {
  let ke = 0
  const r = await tanpaJeda(() => (ke++ < 5 ? sibuk() : new Response(ev('selesai'))))
  expect(r.hasil).toBe('selesai')
  expect(r.jeda).toEqual(Array(5).fill(3000))
  expect(r.kabar).toEqual([...Array(5).fill('sibuk'), 'sambung'])
})

test('giliran tidak lepas sampai 90 detik: berhenti sebagai sibuk', async () => {
  const r = await tanpaJeda(sibuk)
  expect(r.hasil).toBe('sibuk')
  expect(r.jeda).toEqual(Array(30).fill(3000))
})

test('galat `agen_sedang_jalan` di dalam aliran juga ditunggu', async () => {
  let ke = 0
  const r = await tanpaJeda(() => new Response(ke++ ? ev('selesai') : ev('galat', { kode: 'agen_sedang_jalan' })))
  expect(r.hasil).toBe('selesai')
  expect(r.jeda).toEqual([3000])
})
