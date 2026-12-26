import { expect, test, type Page } from '@playwright/test'

// Satu ruang dipakai bergantian: server membatasi 30 ruang baru per jam.
test.describe.configure({ mode: 'serial' })

let page: Page
const langgaran: string[] = []

test.beforeAll(async ({ browser }) => {
  page = await browser.newPage()
  page.on('console', (m) => m.text().includes('Content Security Policy') && langgaran.push(m.text()))
})
test.afterAll(() => page.close())

const contoh = (nama: string) => `../contoh/${nama}.xlsx`
const laporan = () => page.getByRole('region', { name: 'Laporan', exact: true })
const pesan = () => page.getByRole('region', { name: 'Pesan', exact: true })
const kirimBerkas = (isi: Parameters<ReturnType<Page['getByLabel']>['setInputFiles']>[0]) =>
  page.getByLabel('Berkas laporan (.xlsx)').setInputFiles(isi)

const PESAN = [
  ['2026-12-15', 'Banding Anda untuk SIM-1001 disetujui. Klaim pembeli ditolak dan ongkir retur tidak dibebankan kepada Penjual.'],
  ['2026-12-08', 'Klaim paket hilang SIM-1002 disetujui sebesar Rp4.264.650. Dana masuk dalam 3-7 hari kerja.'],
  ['2026-12-14', 'Banding Anda untuk SIM-1005 ditolak karena bukti kondisi barang sebelum dikirim tidak dilampirkan.'],
  ['2026-12-12', 'Banding Anda untuk SIM-1006 disetujui.'],
  ['2026-12-18', 'Setelah peninjauan ulang, banding Anda untuk SIM-1006 ditolak. Dana dikembalikan kepada pembeli.'],
  ['2026-12-17', 'Kabar baik! Untuk kasus SIM-1008 kami berpihak kepada toko Anda.'],
  ['2026-12-19', 'Mohon maaf atas ketidaknyamanannya. Laporan SIM-1010 sudah kami teruskan ke tim terkait dan akan diprioritaskan.'],
  ['2026-12-22', 'Klaim barang rusak SIM-1015 disetujui sebesar Rp320.000. Dana masuk dalam 3-7 hari kerja.'],
]

test('unggah tiga berkas contoh dan tempel pesan', async () => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Pakai laporan saya' }).click()
  await expect(page).toHaveURL(/#data$/)
  await expect(page.getByRole('heading', { level: 1, name: 'Data' })).toBeFocused()
  await page.goBack()
  await expect(page.getByRole('button', { name: 'Pakai laporan saya' })).toBeVisible()
  await page.goForward()

  await kirimBerkas(['penghasilan-agustus-september', 'penghasilan-desember', 'pesanan'].map(contoh))
  await expect(laporan().getByRole('listitem')).toHaveCount(3)

  // Pengingat privasi harus terbaca sebelum kotaknya.
  const atas = (await page.getByText('Jangan tempel data pribadi pembeli.').boundingBox())!
  const kotak = page.getByLabel('Teks pesan')
  expect(atas.y).toBeLessThan((await kotak.boundingBox())!.y)

  for (const [i, [tanggal, teks]] of PESAN.entries()) {
    await page.getByLabel('Tanggal pesan').fill(tanggal)
    await kotak.fill(teks)
    await page.getByRole('button', { name: 'Simpan pesan' }).click()
    await expect(pesan().locator('li.pesan')).toHaveCount(i + 1)
    await expect(kotak).toHaveValue('')
  }

  // Ruang ini memakai tanggal mesin, jadi angka dan urutan di meja tidak diperiksa.
  const arti = [
    ['untuk SIM-1001 disetujui', 'Banding disetujui'],
    ['paket hilang SIM-1002', 'Klaim disetujui'],
    ['SIM-1005 ditolak', 'Banding ditolak'],
    ['SIM-1006 disetujui', 'Banding disetujui'],
    ['SIM-1006 ditolak', 'Banding ditolak'],
    ['berpihak', 'Belum jelas'],
    ['SIM-1010', 'Bukan keputusan'],
    ['SIM-1015', 'Klaim disetujui'],
  ]
  for (const [potongan, label] of arti) {
    await expect(pesan().locator('li.pesan', { hasText: potongan }).locator('.arti')).toContainText(label)
  }
  await page.getByRole('link', { name: 'Meja kerja' }).click()
  await expect(page.getByRole('region', { name: 'Perlu kamu' })).toContainText('SIM-1008')
  await expect(page.getByText('Potongan sah (4)')).toBeVisible()
})

test('arti pesan bisa dikoreksi', async () => {
  await page.getByRole('link', { name: 'Data' }).click()
  const baris = pesan().locator('li.pesan', { hasText: 'berpihak' })
  await baris.getByText('Koreksi arti SIM-1008').click()
  await baris.getByLabel('Arti pesan').selectOption({ label: 'Banding disetujui' })
  await baris.getByRole('button', { name: 'Simpan arti' }).click()
  await expect(baris).toContainText('dikoreksi kamu')
  await expect(baris).toBeFocused()
  await expect(page.getByRole('status').filter({ hasText: 'Arti disimpan.' })).toBeVisible()
  await page.goBack()
  await expect(page.getByRole('region', { name: 'Siap ditinjau' })).toContainText('SIM-1008')
})

test('berkas salah menjelaskan perbaikannya', async () => {
  await page.goto('/#data')
  await kirimBerkas('e2e/tanpa-kolom.xlsx')
  await expect(page.getByRole('alert')).toContainText('tanpa-kolom.xlsx')
  await expect(page.getByRole('alert')).toContainText('Kolom "Status Pesanan" tidak ditemukan. Unduh ulang laporan dari Seller Centre')
  await kirimBerkas(contoh('pesanan'))
  await expect(page.getByRole('alert')).toContainText('Laporan ini sudah masuk.')
  await expect(laporan().getByRole('listitem')).toHaveCount(3)
})

test('berkas 5 MB ditolak sebelum dikirim', async () => {
  const kiriman: string[] = []
  const catat = (r: { method(): string; url(): string }) => r.method() === 'POST' && kiriman.push(r.url())
  page.on('request', catat)
  await kirimBerkas({ name: 'besar.xlsx', mimeType: 'application/octet-stream', buffer: Buffer.alloc(5 * 1024 * 1024) })
  await expect(page.getByRole('alert')).toContainText('Unduh per minggu, lalu unggah satu per satu.')
  page.off('request', catat)
  expect(kiriman).toEqual([])
})

test('laporan bisa dihapus, alasan penolakan dari server tampil', async () => {
  const baris = laporan().getByRole('listitem').filter({ hasText: 'pesanan.xlsx' })
  const pesanTolak = 'Laporan ini jadi bukti kasus yang sudah ditagih, jadi tidak bisa dihapus.'
  page.on('dialog', (d) => d.accept())
  await page.route('**/api/laporan/*', (r) =>
    r.fulfill({ status: 409, json: { kode: 'status_tidak_sah', pesan: pesanTolak } }),
  )
  await baris.getByRole('button', { name: 'Hapus pesanan.xlsx' }).click()
  await expect(page.getByRole('alert')).toContainText(pesanTolak)
  await page.unroute('**/api/laporan/*')
  await baris.getByRole('button', { name: 'Hapus pesanan.xlsx' }).click()
  await expect(laporan().getByRole('listitem')).toHaveCount(2)
  await expect(laporan().getByRole('heading', { name: 'Laporan' })).toBeFocused()
  await expect(page.getByRole('status').filter({ hasText: 'Laporan dihapus.' })).toBeVisible()
})

test('tidak ada pelanggaran CSP di halaman data', async () => {
  await page.setViewportSize({ width: 360, height: 640 })
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0)
  expect(langgaran).toEqual([])
})

const ringkasan = (mode_ai: boolean) => ({
  jumlah_pesanan: 0,
  angka: { bisa_ditagih: 0, sedang_ditagih: 0, kembali: 0, butuh_jawaban: 0 },
  kasus: [],
  jalan: null,
  mode: 'sendiri',
  mode_ai,
  hari_ini: '2026-12-28',
})

test('tanpa AI gambar diarahkan ke tempel teks', async ({ page }) => {
  await page.route('**/api/ruang', (r) => r.fulfill({ json: ringkasan(false) }))
  await page.route('**/api/data', (r) => r.fulfill({ json: { laporan: [], pesan: [] } }))
  await page.goto('/#data')
  await expect(page.getByText('gambar tidak bisa dibaca. Salin teks pesannya, lalu tempel')).toBeVisible()
  await expect(page.getByLabel('Gambar pesan')).toHaveCount(0)
})

const satuPesan = (ubah: object) => ({
  id: 'p',
  asal: 'tempel',
  teks: 'Banding disetujui',
  tanggal: '2026-12-20',
  dibenarkan: true,
  dibaca: true,
  keputusan: [],
  ...ubah,
})

async function tiru(page: Page, pesan: object[] = [], ubah: object = {}) {
  await page.route('**/api/ruang', (r) => r.fulfill({ json: { ...ringkasan(false), ...ubah } }))
  await page.route('**/api/data', (r) => r.fulfill({ json: { laporan: [], pesan } }))
}

test('data dihapus saat menyimpan tidak membuat ruang baru', async ({ page }) => {
  await tiru(page)
  let muat = 0
  page.on('request', (r) => r.url().endsWith('/api/ruang') && muat++)
  await page.route('**/api/pesan', (r) =>
    r.fulfill({ status: 410, json: { kode: 'ruang_dihapus', pesan: 'Data ini sudah dihapus otomatis.' } }),
  )
  await page.goto('/#data')
  await page.getByLabel('Teks pesan').fill('UJI')
  await page.getByRole('button', { name: 'Simpan pesan' }).click()
  await expect(page.getByText('Data ini sudah dihapus otomatis.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Coba dengan toko contoh' })).toBeVisible()
  await page.waitForLoadState('networkidle')
  expect(muat).toBe(1)
})

test('tanggal pesan kembali ke hari ini sesudah disimpan', async ({ page }) => {
  await tiru(page)
  const tanggal: string[] = []
  await page.route('**/api/pesan', (r) => {
    tanggal.push(r.request().postDataJSON().tanggal)
    return r.fulfill({ json: { id: 'p' } })
  })
  await page.goto('/#data')
  const kotak = page.getByLabel('Teks pesan')
  await page.getByLabel('Tanggal pesan').fill('2026-12-15')
  for (const teks of ['UJI satu', 'UJI dua']) {
    await kotak.fill(teks)
    await page.getByRole('button', { name: 'Simpan pesan' }).click()
    await expect(kotak).toHaveValue('')
  }
  expect(tanggal).toEqual(['2026-12-15', '2026-12-28'])
})

test('galat koreksi tampil di pesannya', async ({ page }) => {
  const k = { id: 'k', nomor_pesanan: '?', jenis: 'tidak_jelas', nominal: null, dibaca_oleh: 'aturan' }
  await tiru(page, [satuPesan({ keputusan: [k] })])
  let kirim = 0
  await page.route('**/api/keputusan/k/koreksi', (r) => {
    kirim++
    return r.fulfill({ status: 400, json: { kode: 'masukan_salah', pesan: 'Isian belum benar.' } })
  })
  await page.goto('/#data')
  const baris = page.locator('li.pesan')
  await baris.getByText('Koreksi arti').click()
  await expect(baris.getByLabel('Rupiah disetujui (kosong = tidak diubah)')).toBeVisible()
  await baris.getByLabel('Arti pesan').selectOption({ label: 'Banding disetujui' })
  await baris.getByRole('button', { name: 'Simpan arti' }).click()
  await expect(baris.getByLabel('Nomor pesanan')).toHaveJSProperty('validity.valueMissing', true)
  expect(kirim).toBe(0)
  await baris.getByLabel('Nomor pesanan').fill('UJI-9')
  await baris.getByRole('button', { name: 'Simpan arti' }).click()
  await expect(baris.getByRole('alert')).toHaveText('Nomor pesanan tidak ada di laporanmu.')
  // Angka di luar batas juga ditolak server, jadi sebabnya tidak bisa dipastikan.
  await baris.getByLabel('Rupiah disetujui').fill('9000000000000')
  await baris.getByRole('button', { name: 'Simpan arti' }).click()
  await expect(baris.getByRole('alert')).toHaveText('Isian belum benar.')
})

test('galat muat ulang tidak menimpa galat aksi', async ({ page }) => {
  await tiru(page)
  await page.route('**/api/pesan', async (r) => {
    await page.route('**/api/data', (d) => d.fulfill({ status: 500, json: { kode: 'gangguan', pesan: 'Muat gagal.' } }))
    await r.fulfill({ status: 400, json: { kode: 'masukan_salah', pesan: 'Isian belum benar.' } })
  })
  await page.goto('/#data')
  await page.getByLabel('Teks pesan').fill('UJI')
  await page.getByRole('button', { name: 'Simpan pesan' }).click()
  await expect(page.getByRole('button', { name: 'Simpan pesan' })).toHaveAttribute('aria-disabled', 'false')
  await expect(page.getByRole('alert')).toHaveText('Isian belum benar.')
})

test('ruang contoh mengingatkan data tambahan bisa hilang, isian berkas ditandai sibuk', async ({ page }) => {
  await tiru(page, [], { mode: 'contoh' })
  await page.route('**/api/pesan', () => {})
  await page.goto('/#data')
  await expect(page.getByText('Mengulang toko contoh menghapus data yang kamu tambahkan di sini.')).toBeVisible()
  await page.getByLabel('Teks pesan').fill('UJI')
  await page.getByRole('button', { name: 'Simpan pesan' }).click()
  await expect(page.getByLabel('Berkas laporan (.xlsx)')).toHaveAttribute('aria-disabled', 'true')
})

test('teks gambar harus dibenarkan', async ({ page }) => {
  const csp: string[] = []
  page.on('console', (m) => m.text().includes('Content Security Policy') && csp.push(m.text()))
  let pesan: object[] = []
  let kirim = 0
  let penuh = true
  let dibenarkan: unknown
  await page.addInitScript(() => {
    const asli = window.fetch
    window.fetch = async (alamat, opsi) => {
      if (opsi?.body instanceof FormData) {
        const berkas = opsi.body.get('berkas') as Blob
        const { width, height } = await createImageBitmap(berkas)
        Object.assign(window, {
          kiriman: { ukuran: berkas.size, isi: await berkas.text(), tanggal: opsi.body.get('tanggal'), width, height },
        })
      }
      return asli(alamat, opsi)
    }
  })
  await page.route('**/api/ruang', (r) => r.fulfill({ json: ringkasan(true) }))
  await page.route('**/api/data', (r) => r.fulfill({ json: { laporan: [], pesan } }))
  await page.route('**/api/pesan/gambar', (r) => {
    kirim++
    if (penuh) {
      penuh = false
      return r.fulfill({ status: 429, json: { kode: 'terlalu_sering', pesan: 'Terlalu sering. Coba lagi nanti.' } })
    }
    const id = pesan.length ? 'h' : 'g'
    pesan = [...pesan, satuPesan({ id, asal: 'gambar', teks: 'Banding UJI-1 disetuju', dibenarkan: false, dibaca: false })]
    return r.fulfill({ json: { id, teks: 'Banding UJI-1 disetuju', tanggal: '2026-12-20' } })
  })
  let ditolak = true
  await page.route('**/api/pesan/g/benarkan', (r) => {
    if (ditolak) {
      ditolak = false
      return r.fulfill({ status: 409, json: { kode: 'status_tidak_sah', pesan: 'UJI ditolak.' } })
    }
    dibenarkan = r.request().postDataJSON()
    pesan = [satuPesan({ id: 'g', asal: 'gambar', teks: 'Banding UJI-1 disetujui' }), ...pesan.slice(1)]
    return r.fulfill({ json: {} })
  })
  await page.goto('/#data')

  // Foto besar berderau dengan penanda EXIF berisi lokasi.
  const foto = await page.evaluate(async () => {
    const c = document.createElement('canvas')
    c.width = c.height = 2200
    const x = c.getContext('2d')!
    const titik = x.createImageData(2200, 2200)
    for (let i = 0; i < titik.data.length; i++) titik.data[i] = i % 4 === 3 ? 255 : Math.random() * 256
    x.putImageData(titik, 0, 0)
    return c.toDataURL('image/jpeg', 1).split(',')[1]
  })
  const exif = Buffer.from('Exif\0\0LOKASI-RUMAH')
  const jpeg = Buffer.from(foto, 'base64')
  const buffer = Buffer.concat([jpeg.subarray(0, 2), Buffer.from([0xff, 0xe1, 0, exif.length + 2]), exif, jpeg.subarray(2)])
  expect(buffer.length).toBeGreaterThan(1024 * 1024)

  const pilih = (isi: Buffer) =>
    page.getByLabel('Gambar pesan').setInputFiles({ name: 'foto.jpg', mimeType: 'image/jpeg', buffer: isi })
  const baca = page.getByRole('button', { name: 'Baca gambar' })
  await pilih(buffer)
  // Tanggal yang tidak sah menahan kiriman.
  await page.getByLabel('Tanggal pesan').fill('2026-12-29')
  await baca.click()
  await page.getByLabel('Tanggal pesan').fill('2026-12-20')
  expect(kirim).toBe(0)
  await baca.click()
  await expect(page.getByRole('alert')).toContainText('Coba lagi sebentar lagi.')
  await baca.click()
  await expect(page.getByRole('status').filter({ hasText: 'Gambar sudah dibaca.' })).toBeVisible()
  await expect(page.locator('li.pesan')).toBeFocused()
  await expect(page.getByLabel('Tanggal pesan')).toHaveValue('2026-12-28')

  const kiriman = await page.evaluate(
    () => (window as unknown as { kiriman: { ukuran: number; isi: string; tanggal: string } }).kiriman,
  )
  expect(kiriman.ukuran).toBeLessThanOrEqual(1024 * 1024)
  expect(kiriman.isi).not.toContain('LOKASI-RUMAH')
  expect(kiriman.tanggal).toBe('2026-12-20')

  await expect(page.getByText('Belum dipakai sampai kamu benarkan.')).toBeVisible()
  const gambar = page.getByRole('img', { name: 'Gambar pesan yang dibaca' })
  await expect.poll(() => gambar.evaluate((g: HTMLImageElement) => g.naturalWidth)).toBeGreaterThan(0)
  const teks = page.getByLabel('Teks hasil baca')
  await expect(teks).toHaveValue('Banding UJI-1 disetuju')
  expect(dibenarkan).toBeUndefined()
  await teks.fill('Banding UJI-1 disetujui')
  const benar = page.getByRole('button', { name: 'Sudah benar, pakai teks ini' })
  await benar.click()
  await expect(page.locator('li.pesan').getByRole('alert')).toHaveText('UJI ditolak.')
  await benar.click()
  await expect(teks).toHaveCount(0)
  expect(dibenarkan).toEqual({ teks: 'Banding UJI-1 disetujui' })

  // Tangkapan chat panjang yang sudah kecil: ukurannya utuh, EXIF tetap dibuang, pratinjau lama bertahan.
  const panjang = await page.evaluate(async () => {
    const c = document.createElement('canvas')
    c.width = 1000
    c.height = 6000
    const x = c.getContext('2d')!
    x.fillStyle = '#fff'
    x.fillRect(0, 0, 1000, 6000)
    return c.toDataURL('image/jpeg', 0.8).split(',')[1]
  })
  const asli = Buffer.from(panjang, 'base64')
  await pilih(Buffer.concat([asli.subarray(0, 2), Buffer.from([0xff, 0xe1, 0, exif.length + 2]), exif, asli.subarray(2)]))
  await baca.click()
  await expect(gambar).toHaveCount(2)
  const kedua = await page.evaluate(
    () => (window as unknown as { kiriman: { isi: string; width: number; height: number } }).kiriman,
  )
  expect([kedua.width, kedua.height]).toEqual([1000, 6000])
  expect(kedua.isi).not.toContain('LOKASI-RUMAH')
  expect(csp).toEqual([])
})
