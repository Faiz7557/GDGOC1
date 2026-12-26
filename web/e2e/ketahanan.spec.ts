import { expect, test } from '@playwright/test'

const GEMINI = 'Semua pesan, gambar, dan rincian pesanan yang diperiksa dibaca Gemini dari Google, paket gratis.'

test('teks pesan tampil sebagai teks, lalu cookie yang hilang ditawari mulai lagi', async ({ page, context }) => {
  await page.goto('/')
  await expect(page.getByText('Jangan tempel data pribadi pembeli.')).toBeVisible()
  // Server uji berjalan dalam mode tanpa AI.
  await expect(page.locator('main')).not.toContainText('Gemini')
  await page.getByRole('button', { name: 'Pakai laporan saya' }).click()
  await expect(page.getByText('Jangan tempel data pribadi pembeli.')).toBeVisible()
  await expect(page.locator('main')).not.toContainText('Gemini')

  const teks = '<script>window.kena = 1</script><img src=x onerror="window.kena = 1"> SIM-9999'
  const kotak = page.getByLabel('Teks pesan')
  await kotak.fill(teks)
  await page.getByRole('button', { name: 'Simpan pesan' }).click()
  await expect(page.locator('li.pesan')).toContainText(teks)
  expect(await page.evaluate(() => 'kena' in window)).toBe(false)

  await context.clearCookies()
  await kotak.fill('pesan kedua')
  await page.getByRole('button', { name: 'Simpan pesan' }).click()
  await expect(page.getByRole('status').filter({ hasText: 'Cookie di peramban ini hilang' })).toContainText(
    'Mulai lagi di bawah.',
  )
  await expect(page.getByText('Data tidak ditemukan.')).toHaveCount(0)
  await page.getByRole('button', { name: 'Pakai laporan saya' }).click()
  await expect(page.getByLabel('Teks pesan')).toBeVisible()
})

test('mode AI: layar depan menyebut apa saja yang dibaca Gemini', async ({ page }) => {
  await page.route('**/api/ruang', (r) => r.fulfill({ json: { mode: 'kosong', mode_ai: true, kasus: [] } }))
  await page.goto('/')
  await expect(page.locator('main')).toContainText(GEMINI)
})
