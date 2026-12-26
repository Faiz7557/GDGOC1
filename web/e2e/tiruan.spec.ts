import { expect, test, type Page } from '@playwright/test'

const ringkasan = (ubah: object = {}) => ({
  jumlah_pesanan: 15,
  angka: { bisa_ditagih: 1000, sedang_ditagih: 0, kembali: 0, butuh_jawaban: 0 },
  kasus: [] as object[],
  jalan_periksa: null as object | null,
  mode: 'contoh',
  mode_ai: true,
  hari_ini: '2026-12-28',
  ...ubah,
})

const tiru = (page: Page, ubah?: object) => page.route('**/api/ruang', (r) => r.fulfill({ json: ringkasan(ubah) }))
const menu = (page: Page) => page.locator('details.menu')
const bukaMenu = (page: Page) => page.locator('summary', { hasText: 'Menu' }).click()
const tidakAda = 'Tidak ada yang perlu ditagih dari 15 pesanan.'

for (const [status, tampil, periksa] of [
  ['jalan', 'Sedang diperiksa', 0],
  ['gagal', '15 pesanan sudah masuk, belum diperiksa.', 1],
  ['selesai', tidakAda, 0],
] as const) {
  test(`mode AI tanpa kasus, jalan ${status}`, async ({ page }) => {
    await tiru(page, { jalan_periksa: { id: 'j', status } })
    // Halaman juga membaca jalannya; tanpa tiruan, server asli menjawab "cookie hilang".
    await page.route('**/api/jalan/j', (r) => r.fulfill({ json: { id: 'j', status, rencana: [], langkah: [] } }))
    await page.route('**/api/jalan/j/lanjut', () => {})
    await page.goto('/')
    await expect(page.getByText(tampil)).toBeVisible()
    await expect(page.getByText(tidakAda)).toHaveCount(status === 'selesai' ? 1 : 0)
    await expect(page.getByRole('button', { name: 'Periksa laporan' })).toHaveCount(periksa)
  })
}

test('hapus berhasil lalu muat gagal tidak menampilkan data lama', async ({ page }) => {
  let dihapus = false
  await page.route('**/api/ruang', (r) => {
    if (r.request().method() === 'DELETE') {
      dihapus = true
      return r.fulfill({ json: { dihapus: true } })
    }
    return dihapus ? r.abort() : r.fulfill({ json: ringkasan() })
  })
  await page.goto('/')
  await bukaMenu(page)
  await page.getByRole('button', { name: 'Hapus semua data' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Hapus semua data' }).click()
  await expect(page.getByRole('alert')).toContainText('Tidak tersambung.')
  await expect(page.getByTestId('bisa-ditagih')).toHaveCount(0)
})

test('muat pertama hanya satu GET', async ({ page }) => {
  let jumlah = 0
  await page.route('**/api/ruang', (r) => {
    jumlah++
    return r.fulfill({ json: ringkasan() })
  })
  await page.goto('/')
  await expect(page.getByTestId('bisa-ditagih')).toBeVisible()
  await page.waitForLoadState('networkidle')
  expect(jumlah).toBe(1)
})

test('jaringan putus dijelaskan', async ({ page }) => {
  await page.route('**/api/ruang', (r) => r.abort())
  await page.goto('/')
  await expect(page.getByRole('alert')).toContainText('Tidak tersambung. Cek internet, lalu coba lagi.')
})

test('selagi sibuk ada tandanya dan dialog hapus tidak terbuka', async ({ page }) => {
  await tiru(page)
  let lepas = () => {}
  const tahan = new Promise<void>((r) => (lepas = r))
  await page.route('**/api/ruang/contoh', async (r) => {
    await tahan
    await r.fulfill({ json: {} })
  })
  await page.goto('/')
  await bukaMenu(page)
  await page.getByRole('button', { name: 'Ulang toko contoh' }).click()
  await expect(page.getByRole('status').filter({ hasText: 'Memproses…' })).toBeVisible()
  await bukaMenu(page)
  const hapus = page.getByRole('button', { name: 'Hapus semua data' })
  await expect(hapus).toHaveAttribute('aria-disabled', 'true')
  await hapus.click({ force: true })
  await expect(page.getByRole('dialog')).toBeHidden()
  lepas()
})

test('menu tertutup dengan Escape dan klik di luar', async ({ page }) => {
  await tiru(page)
  await page.goto('/')
  await bukaMenu(page)
  await page.keyboard.press('Escape')
  await expect(menu(page)).not.toHaveAttribute('open')
  await expect(page.locator('summary', { hasText: 'Menu' })).toBeFocused()
  await bukaMenu(page)
  await page.getByRole('heading', { level: 1 }).click()
  await expect(menu(page)).not.toHaveAttribute('open')
})

test('daftar berperan list dan teks lipatan mengikuti keadaan', async ({ page }) => {
  const k = { id: 'a', nomor_pesanan: 'UJI-1', jenis: 'banding_menang', status: 'tidak_ditagih', nominal: null }
  await tiru(page, { kasus: [{ ...k, jalur: null, butuh: null, alasan: 'banding_kalah', tenggat: null, janji_sampai: null }] })
  await page.goto('/')
  await expect(page.getByText('lihat alasannya')).toBeVisible()
  await page.getByText('Potongan sah (1)').click()
  await expect(page.getByText('sembunyikan')).toBeVisible()
  await expect(page.getByText('lihat alasannya')).toBeHidden()
  await expect(page.locator('ul')).toHaveAttribute('role', 'list')
})
