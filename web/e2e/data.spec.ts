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

  await page.getByRole('link', { name: 'Meja kerja' }).click()
  await expect(page.getByTestId('bisa-ditagih')).toHaveText('Rp6.059.500')
  await expect(page.getByText('Potongan sah (4)')).toBeVisible()
  await expect(page.getByRole('region', { name: 'Perlu kamu' }).locator('.nomor')).toHaveText([
    'SIM-1007',
    'SIM-1009',
    'SIM-1008',
    'SIM-1010',
  ])
})

test('arti pesan bisa dikoreksi', async () => {
  await page.getByRole('link', { name: 'Data' }).click()
  const baris = pesan().locator('li.pesan', { hasText: 'berpihak' })
  await baris.getByText('Koreksi arti SIM-1008').click()
  await baris.getByLabel('Arti pesan').selectOption({ label: 'Banding disetujui' })
  await baris.getByRole('button', { name: 'Simpan arti' }).click()
  await expect(baris).toContainText('dikoreksi kamu')
  await page.goBack()
  await expect(page.getByTestId('bisa-ditagih')).toHaveText('Rp6.088.000')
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

test('teks gambar harus dibenarkan', async ({ page }) => {
  let pesan: object[] = []
  let penuh = true
  let dibenarkan: unknown
  await page.addInitScript(() => {
    const asli = window.fetch
    window.fetch = async (alamat, opsi) => {
      if (opsi?.body instanceof FormData) {
        const berkas = opsi.body.get('berkas') as Blob
        Object.assign(window, {
          kiriman: { ukuran: berkas.size, isi: await berkas.text(), tanggal: opsi.body.get('tanggal') },
        })
      }
      return asli(alamat, opsi)
    }
  })
  await page.route('**/api/ruang', (r) => r.fulfill({ json: ringkasan(true) }))
  await page.route('**/api/data', (r) => r.fulfill({ json: { laporan: [], pesan } }))
  await page.route('**/api/pesan/gambar', (r) => {
    if (penuh) {
      penuh = false
      return r.fulfill({ status: 429, json: { kode: 'terlalu_sering', pesan: 'Terlalu sering. Coba lagi nanti.' } })
    }
    pesan = [
      { id: 'g', asal: 'gambar', teks: 'Banding UJI-1 disetuju', tanggal: '2026-12-20', dibenarkan: false, dibaca: false, keputusan: [] },
    ]
    return r.fulfill({ json: { id: 'g', teks: 'Banding UJI-1 disetuju', tanggal: '2026-12-20' } })
  })
  await page.route('**/api/pesan/g/benarkan', (r) => {
    dibenarkan = r.request().postDataJSON()
    pesan = [{ ...pesan[0], teks: 'Banding UJI-1 disetujui', dibenarkan: true }]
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

  await page.getByLabel('Tanggal pesan').fill('2026-12-20')
  const pilih = () => page.getByLabel('Gambar pesan').setInputFiles({ name: 'foto.jpg', mimeType: 'image/jpeg', buffer })
  await pilih()
  await expect(page.getByRole('alert')).toContainText('Coba lagi sebentar lagi.')
  await pilih()

  const kiriman = await page.evaluate(
    () => (window as unknown as { kiriman: { ukuran: number; isi: string; tanggal: string } }).kiriman,
  )
  expect(kiriman.ukuran).toBeLessThanOrEqual(1024 * 1024)
  expect(kiriman.isi).not.toContain('LOKASI-RUMAH')
  expect(kiriman.tanggal).toBe('2026-12-20')

  await expect(page.getByText('Belum dipakai sampai kamu benarkan.')).toBeVisible()
  await expect(page.getByRole('img', { name: 'Gambar pesan yang dibaca' })).toHaveJSProperty('complete', true)
  const teks = page.getByLabel('Teks hasil baca')
  await expect(teks).toHaveValue('Banding UJI-1 disetuju')
  expect(dibenarkan).toBeUndefined()
  await teks.fill('Banding UJI-1 disetujui')
  await page.getByRole('button', { name: 'Sudah benar, pakai teks ini' }).click()
  await expect(teks).toHaveCount(0)
  expect(dibenarkan).toEqual({ teks: 'Banding UJI-1 disetujui' })
})
