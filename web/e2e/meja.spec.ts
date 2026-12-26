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

const tombolContoh = () => page.getByRole('button', { name: 'Coba dengan toko contoh' })
const total = () => page.getByTestId('bisa-ditagih')

async function tabKe(nama: string | RegExp) {
  const tujuan = page.getByRole('button', { name: nama }).or(page.locator('summary', { hasText: nama }))
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press('Tab')
    if (await tujuan.and(page.locator(':focus')).count()) return
  }
  throw new Error(`tidak terjangkau papan ketik: ${nama}`)
}

test('toko contoh menampilkan angka utama', async () => {
  await page.goto('/')
  await expect(page.getByText('Google boleh memakainya untuk memperbaiki produknya.')).toBeVisible()
  await tombolContoh().click()
  await expect(total()).toHaveText('Rp6.059.500')
  await expect(page.getByText('Potongan sah (4)')).toBeVisible()
  await expect(page.getByText('Mode tanpa AI')).toBeVisible()
  await page.reload()
  await expect(total()).toHaveText('Rp6.059.500')
})

test('urut tenggat lalu rupiah', async () => {
  const perlu = page.getByRole('region', { name: 'Perlu kamu' }).getByRole('listitem')
  await expect(perlu).toHaveCount(4)
  const teks = await perlu.allInnerTexts()
  const letak = (nomor: string) => teks.findIndex((t) => t.includes(nomor))
  expect(letak('SIM-1007')).toBeGreaterThanOrEqual(0)
  expect(letak('SIM-1007')).toBeLessThan(letak('SIM-1010'))
  await expect(perlu.filter({ hasText: 'SIM-1007' })).toContainText('sisa 4 hari')
  await expect(perlu.filter({ hasText: 'SIM-1007' })).toContainText('Butuh jawabanmu')
})

test('360 px tanpa geser samping', async () => {
  await page.setViewportSize({ width: 360, height: 640 })
  await page.getByText('Potongan sah (4)').click()
  await expect(page.getByText('Banding ditolak')).toBeVisible()
  const lebih = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)
  expect(lebih).toBeLessThanOrEqual(0)
  await page.setViewportSize({ width: 1280, height: 800 })
})

test('hapus semua data meminta konfirmasi', async () => {
  const dialog = page.getByRole('dialog', { name: 'Hapus semua data?' })
  await page.locator('summary', { hasText: 'Menu' }).click()
  await page.getByRole('button', { name: 'Hapus semua data' }).click()
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: 'Batal' }).click()
  await expect(dialog).toBeHidden()
  await expect(total()).toHaveText('Rp6.059.500')

  await page.locator('summary', { hasText: 'Menu' }).click()
  await page.getByRole('button', { name: 'Hapus semua data' }).click()
  await dialog.getByRole('button', { name: 'Hapus semua data' }).click()
  await expect(tombolContoh()).toBeVisible()
})

test('bisa dipakai dengan papan ketik saja', async () => {
  await page.goto('/')
  await tabKe('Coba dengan toko contoh')
  await page.keyboard.press('Enter')
  await expect(total()).toHaveText('Rp6.059.500')
  await expect(page.getByRole('heading', { level: 1 })).toBeFocused()

  await tabKe(/Potongan sah/)
  await page.keyboard.press('Enter')
  await expect(page.getByText('Banding ditolak')).toBeVisible()

  await page.goto('/')
  await expect(total()).toBeVisible()
  await tabKe('Menu')
  await page.keyboard.press('Enter')
  await tabKe('Hapus semua data')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('button', { name: 'Batal' })).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toBeHidden()
  await expect(total()).toBeVisible()
})

test('ruang yang sudah dihapus kembali ke layar pertama', async () => {
  await page.context().clearCookies()
  await page.context().addCookies([{ name: 'ruang', value: 'tidak-ada', domain: 'localhost', path: '/' }])
  await page.goto('/')
  await expect(page.getByText('Data ini sudah dihapus otomatis.')).toBeVisible()
  await tombolContoh().click()
  await expect(total()).toHaveText('Rp6.059.500')
})

test('mode AI sebelum diperiksa menjelaskan langkah berikutnya', async () => {
  await page.route('**/api/ruang', (r) =>
    r.fulfill({
      json: {
        jumlah_pesanan: 15,
        angka: { bisa_ditagih: 0, sedang_ditagih: 0, kembali: 0, butuh_jawaban: 0 },
        kasus: [],
        jalan: null,
        mode: 'contoh',
        mode_ai: true,
        hari_ini: '2026-12-28',
      },
    }),
  )
  await page.goto('/')
  await expect(page.getByText('15 pesanan sudah masuk, belum diperiksa.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Periksa laporan' })).toBeVisible()
  await page.unroute('**/api/ruang')
})

test('tidak ada pelanggaran CSP', async () => {
  // Tanpa headernya, daftar pelanggaran yang kosong tidak membuktikan apa-apa.
  expect((await page.request.get('/')).headers()['content-security-policy']).toContain("default-src 'self'")
  expect(langgaran).toEqual([])
})
