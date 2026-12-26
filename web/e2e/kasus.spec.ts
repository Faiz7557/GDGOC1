import { expect, test, type Page } from '@playwright/test'

// Satu ruang contoh dipakai bergantian: server membatasi 30 ruang baru per jam.
test.describe.configure({ mode: 'serial' })

let page: Page
const langgaran: string[] = []

test.beforeAll(async ({ browser }) => {
  // Konteks sendiri supaya "tab lain" berbagi cookie.
  page = await (await browser.newContext()).newPage()
  page.on('console', (m) => m.text().includes('Content Security Policy') && langgaran.push(m.text()))
  await page.goto('/')
  await page.getByRole('button', { name: 'Coba dengan toko contoh' }).click()
  await expect(page.getByTestId('bisa-ditagih')).toBeVisible()
})
test.afterAll(() => page.close())

async function buka(p: Page, nomor: string) {
  await p.goto('/')
  await p.getByRole('link', { name: nomor }).click()
  await expect(p.getByRole('heading', { level: 1 })).toContainText(nomor)
}

async function susun(p: Page, nomor: string) {
  await buka(p, nomor)
  const tombol = p.getByRole('button', { name: 'Susun surat' })
  await expect(tombol.or(p.getByLabel('Isi surat (bisa diubah)'))).toBeVisible()
  if (await tombol.isVisible()) await tombol.click()
  await expect(p.getByLabel('Isi surat (bisa diubah)')).toBeVisible()
}

const setujui = (p: Page) => p.getByRole('button', { name: 'Setujui dan kirim' })
const izin = (p: Page) => p.getByRole('region', { name: 'Ringkasan izin' })
const bukti = (p: Page) => p.getByRole('region', { name: 'Bukti' })
const tanya = (p: Page) => p.getByRole('region', { name: 'Pertanyaan' })

test('tiap angka menunjuk sumbernya', async () => {
  await buka(page, 'SIM-1001')
  await expect(page.getByRole('heading', { level: 1 })).toBeFocused()
  const baris = bukti(page).getByRole('listitem').filter({ hasText: /baris \d+/ })
  await expect(baris).not.toHaveAttribute('aria-current', 'true')
  await page.getByRole('button', { name: /Rp1\.953\.000.*lihat sumbernya/ }).click()
  await expect(baris).toHaveAttribute('aria-current', 'true')
  await expect(baris).toContainText('-Rp1.953.000')
  await expect(baris).toBeFocused()
})

test('nominal dan dasar aturan tidak bisa diubah', async () => {
  await susun(page, 'SIM-1001')
  const surat = page.getByRole('region', { name: 'Surat' })
  await expect(surat.getByRole('textbox')).toHaveCount(1)
  await expect(surat.getByRole('textbox')).not.toHaveValue(/Rp|Diminta kembali|Dasar/)
  await expect(surat).toContainText('Diminta kembali: Rp1.953.000')
  await expect(surat).toContainText('Permendag 19/2026')
  await expect(page.locator('[contenteditable]')).toHaveCount(0)
})

test('ringkasan izin terlihat bersama tombol', async () => {
  await page.setViewportSize({ width: 360, height: 640 })
  await setujui(page).evaluate((e) => e.scrollIntoView({ block: 'end' }))
  for (const bagian of [
    izin(page).getByText('Rp1.953.000', { exact: true }),
    izin(page).getByText('Platform tiruan', { exact: true }),
    izin(page).getByText('Banding Anda untuk SIM-1001 disetujui'),
    setujui(page),
  ]) {
    await expect(bagian).toBeInViewport({ ratio: 0.98 }) // sisa piksel pecahan dari scrollIntoView
  }
  await expect(izin(page).getByRole('button', { name: 'lihat lengkap' })).toHaveCount(0)

  // Kutipan contoh cuma satu baris, jadi yang panjang ditiru.
  await page.route('**/api/kasus/*', async (r) => {
    const k = await (await r.fetch()).json()
    k.surat.isi = k.surat.isi.replace('untuk SIM-1001 disetujui.', `untuk SIM-1001 disetujui. ${'Klaim pembeli ditolak. '.repeat(6)}`)
    await r.fulfill({ json: k })
  })
  await page.reload()
  await setujui(page).evaluate((e) => e.scrollIntoView({ block: 'end' }))
  await expect(izin(page).getByText('Rp1.953.000', { exact: true })).toBeInViewport()
  await izin(page).getByRole('button', { name: 'lihat lengkap' }).click()
  await expect(izin(page).getByRole('button', { name: 'ringkas' })).toBeVisible()
  await page.unroute('**/api/kasus/*')
  await page.reload()
  const lebih = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)
  expect(lebih).toBeLessThanOrEqual(0)
  await page.setViewportSize({ width: 1280, height: 800 })
})

test('surat berubah di tab lain', async () => {
  const lain = await page.context().newPage()
  await susun(lain, 'SIM-1001')
  await lain.getByLabel('Isi surat (bisa diubah)').fill('Mohon potongan ongkos kirim retur ini ditinjau.')
  await lain.getByRole('button', { name: 'Simpan sebagai versi baru' }).click()
  await expect(lain.getByRole('status').filter({ hasText: 'Versi baru disimpan.' })).toBeVisible()
  await lain.close()

  const lama = await page.getByLabel('Isi surat (bisa diubah)').inputValue()
  await setujui(page).click()
  await expect(page.getByRole('alert')).toContainText('Surat ini sudah diubah. Tinjau versi terbaru.')
  // Versi baru tidak boleh tersetujui, atau bahkan tampil, tanpa diminta.
  await expect(page.getByLabel('Isi surat (bisa diubah)')).toHaveValue(lama)
  await expect(setujui(page)).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('button', { name: 'Tinjau versi terbaru' }).click()
  await expect(page.getByLabel('Isi surat (bisa diubah)')).toHaveValue(
    'Mohon potongan ongkos kirim retur ini ditinjau.',
  )
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('sunting narasi lalu setujui versi baru', async () => {
  const kotak = page.getByLabel('Isi surat (bisa diubah)')
  await kotak.fill('Potongan sebesar Rp5 mohon dikembalikan.')
  await expect(setujui(page)).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('button', { name: 'Simpan sebagai versi baru' }).click()
  await expect(page.getByRole('alert')).toContainText('tanpa angka')
  const narasi = 'Ongkos kirim retur seharusnya tidak dibebankan kepada kami. Mohon dikembalikan.'
  await kotak.fill(narasi)
  await page.getByRole('button', { name: 'Simpan sebagai versi baru' }).click()
  await expect(page.getByText('Versi 3')).toBeVisible()

  // Server merapikan spasi dan baris; bedanya tidak boleh mengunci tombol setuju.
  await kotak.fill(narasi.replace('. ', '.\n\n'))
  await page.getByRole('button', { name: 'Simpan sebagai versi baru' }).click()
  await expect(kotak).toHaveValue(narasi)
  await expect(setujui(page)).toHaveAttribute('aria-disabled', 'false')

  const dikirim = page.waitForRequest((r) => r.url().endsWith('/setujui'))
  await setujui(page).click()
  const badan = (await dikirim).postDataJSON()
  await expect(page.getByRole('region', { name: 'Surat' })).toContainText('Terkirim ke platform tiruan')
  await expect(page.getByRole('region', { name: 'Surat' })).toContainText(narasi)
  await expect(page.getByRole('list', { name: 'Jejak agen' })).toContainText('Mengirim surat')
  await expect(page.getByRole('status').filter({ hasText: 'Surat terkirim.' })).toBeVisible()
  await expect(setujui(page)).toHaveCount(0)
  const kasus = page.url().split('#kasus/')[1]
  const isi = await (await page.request.get(`/api/kasus/${kasus}`)).json()
  expect(isi.surat).toMatchObject({ id: badan.surat_id, sidik: badan.sidik, versi: 3 })
  expect(isi.surat.kiriman).not.toBeNull()
})

test('aliran putus sesudah izin: belum terkirim, bisa dibatalkan atau dilanjutkan', async () => {
  await susun(page, 'SIM-1003')
  await page.route('**/api/jalan/*/lanjut', (r) => r.abort())
  await setujui(page).click()
  await expect(page.getByText('Disetujui, belum terkirim')).toBeVisible({ timeout: 15_000 })
  await expect(page.getByText(/Terkirim ke/)).toHaveCount(0)
  await expect(page.getByRole('region', { name: 'Surat' }).getByRole('textbox')).toHaveCount(0)
  await page.getByRole('button', { name: 'Batalkan persetujuan' }).click()
  await expect(setujui(page)).toBeVisible()

  await setujui(page).click()
  const lanjut = page.getByRole('button', { name: 'Lanjutkan' })
  await expect(lanjut).toBeVisible({ timeout: 15_000 })
  await page.unroute('**/api/jalan/*/lanjut')
  await page.reload()
  await lanjut.click()
  await expect(page.getByRole('region', { name: 'Surat' })).toContainText('Terkirim ke platform tiruan')
})

test('kasus tanpa pesan menampilkan baris laporan', async () => {
  // SIM-1003 sudah terkirim di atas; toko contoh diulang supaya izinnya tampil lagi.
  await page.request.post('/api/ruang/contoh', { headers: { origin: 'http://localhost:4173' } })
  await susun(page, 'SIM-1003')
  await expect(bukti(page)).not.toContainText('Pesan')
  await expect(izin(page)).toContainText(/baris \d+.*-Rp/)
})

test('jangan tagih meminta alasan', async () => {
  await page.getByRole('button', { name: 'Jangan tagih' }).click()
  const dialog = page.getByRole('dialog', { name: 'Jangan tagih kasus ini?' })
  await dialog.getByRole('button', { name: 'Jangan tagih' }).click()
  await expect(dialog).toBeVisible()
  await dialog.getByLabel('Alasan').fill('Sudah dibicarakan langsung.')
  await dialog.getByRole('button', { name: 'Jangan tagih' }).click()
  await expect(dialog).toBeHidden()
  await expect(page.getByText('Ditutup', { exact: true })).toBeVisible()
  await expect(setujui(page)).toHaveCount(0)
})

test('tujuh pertanyaan punya cara menjawab', async () => {
  // foto_timbangan
  await buka(page, 'SIM-1007')
  await expect(tanya(page)).toContainText('Unggah foto paket di atas timbangan sebelum 1 Jan 2027.')
  const foto = await page.screenshot()
  await tanya(page)
    .getByLabel('Foto paket di atas timbangan')
    .setInputFiles({ name: 'timbangan.png', mimeType: 'image/png', buffer: foto })
  await expect(tanya(page)).toHaveCount(0)
  await expect(bukti(page).getByRole('img', { name: 'Foto timbangan' })).toBeVisible()

  // pilihan_lewat_tenggat
  await buka(page, 'SIM-1009')
  await expect(tanya(page)).toContainText('Tetap ajukan keberatan tertulis?')
  await tanya(page).getByRole('button', { name: 'Ya, tetap ajukan' }).click()
  await expect(tanya(page)).toHaveCount(0)

  // arti_pesan (mode tanpa AI)
  await buka(page, 'SIM-1008')
  await expect(tanya(page)).toContainText('Apa arti pesan ini?')
  await expect(tanya(page)).toContainText('kami berpihak kepada toko Anda')
  await tanya(page).getByRole('button', { name: 'Disetujui', exact: true }).click()
  await expect(tanya(page)).toHaveCount(0)

  // keputusan
  await buka(page, 'SIM-1010')
  await expect(tanya(page)).toContainText('Apakah ada pesan yang menyatakan hasil banding SIM-1010?')
  await tanya(page).getByLabel('Tanggal pesan').fill('2026-12-27')
  await tanya(page).getByLabel('Teks pesan').fill('Banding Anda untuk SIM-1010 disetujui.')
  await tanya(page).getByRole('button', { name: 'Simpan pesan' }).click()
  await expect(tanya(page)).toHaveCount(0)

  // Empat lainnya tidak muncul di toko contoh, jadi balasan server ditiru.
  const dikirim: [string, string][] = []
  let cara = ''
  const tiruan = () => ({
    id: 'x',
    jenis: 'klaim_belum_cair',
    nomor_pesanan: 'SIM-2000',
    status: 'ditahan',
    nominal: null,
    bukti: [{ jenis: 'pesan', keputusan_id: 'kp', kutipan: 'Klaim disetujui.', tanggal: '2026-12-01', arti: 'klaim_disetujui', rupiah: null }, ...(dikirim.some(([r]) => r.endsWith('/foto')) ? [{ jenis: 'foto', foto: 'lainnya' }] : [])],
    dasar: { teks: 'd', sumber: 's', tautan: null, dicek: '2026-12-26' },
    pertanyaan: { teks: `Pertanyaan ${cara}`, cara },
    surat: null,
    catatan: null,
    riwayat: [],
  })
  await page.route(/\/api\/(kasus|keputusan|laporan)/, (r) => {
    const q = r.request()
    if (q.method() === 'POST') dikirim.push([new URL(q.url()).pathname, q.postData() ?? ''])
    return r.fulfill({ json: q.method() === 'POST' ? { peringatan: [] } : tiruan() })
  })
  const muat = async (baru: string) => {
    cara = baru
    await page.goto('/')
    await page.goto('/#kasus/x')
    await expect(tanya(page)).toContainText(`Pertanyaan ${cara}`)
  }
  const terkirim = (rute: string, isi: string | RegExp) =>
    expect.poll(() => dikirim.some(([r, b]) => r === rute && (typeof isi === 'string' ? b === isi : isi.test(b)))).toBe(true)

  await muat('isi_angka')
  await tanya(page).getByLabel('Rupiah yang disetujui').fill('1.250.000')
  await tanya(page).getByRole('button', { name: 'Simpan angka' }).click()
  await terkirim('/api/keputusan/kp/koreksi', '{"jenis":"klaim_disetujui","nominal":1250000,"nomor_pesanan":null}')

  await muat('unggah_laporan')
  await tanya(page)
    .getByLabel('Berkas laporan (.xlsx)')
    .setInputFiles('../contoh/penghasilan-desember.xlsx')
  await terkirim('/api/laporan', /.*/)

  await muat('unggah_laporan_atau_belum_masuk')
  await expect(tanya(page).getByLabel('Berkas laporan (.xlsx)')).toBeVisible()
  await tanya(page).getByRole('button', { name: 'Uangnya belum masuk' }).click()
  await terkirim('/api/kasus/x/jawab', '{"belum_masuk":true}')

  await muat('angka_benar_atau_tutup')
  await expect(tanya(page).getByRole('button', { name: 'Tutup kasus' })).toBeVisible()
  await tanya(page).getByRole('button', { name: 'Angkanya benar' }).click()
  await terkirim('/api/kasus/x/jawab', '{"angka_benar":true}')

  await muat('unggah_foto_lalu_tandai')
  const tandai = tanya(page).getByRole('button', { name: 'Sudah saya lampirkan' })
  await expect(tandai).toHaveAttribute('aria-disabled', 'true')
  await tanya(page)
    .getByLabel('Foto bukti')
    .setInputFiles({ name: 'bukti.png', mimeType: 'image/png', buffer: foto })
  await terkirim('/api/kasus/x/foto', /lainnya/)
  await expect(tandai).not.toHaveAttribute('aria-disabled', 'true')
  await tandai.click()
  await terkirim('/api/kasus/x/jawab', '{"bukti_dilampirkan":true}')
  await page.unroute(/\/api\/(kasus|keputusan|laporan)/)
})

test('tidak ada setujui semua', async () => {
  await page.goto('/')
  await expect(page.getByTestId('bisa-ditagih')).toBeVisible()
  await expect(page.getByRole('button', { name: /setujui/i })).toHaveCount(0)
  await susun(page, 'SIM-1002')
  await expect(page.getByRole('button', { name: /setujui/i })).toHaveCount(1)
  await expect(page.getByText(/setujui semua/i)).toHaveCount(0)
})

test('ruang sendiri: salin, unduh, tandai terkirim', async ({ browser }) => {
  const p = await browser.newPage({ permissions: ['clipboard-read', 'clipboard-write'] })
  await p.goto('/')
  await p.getByRole('button', { name: 'Pakai laporan saya' }).click()
  await p
    .getByLabel('Berkas laporan (.xlsx)')
    .setInputFiles(['penghasilan-agustus-september', 'penghasilan-desember', 'pesanan'].map((n) => `../contoh/${n}.xlsx`))
  await expect(p.getByRole('region', { name: 'Laporan', exact: true }).getByRole('listitem')).toHaveCount(3)
  await p.getByLabel('Tanggal pesan').fill('2026-12-15')
  await p.getByLabel('Teks pesan').fill('Banding Anda untuk SIM-1001 disetujui.')
  await p.getByRole('button', { name: 'Simpan pesan' }).click()
  await expect(p.locator('li.pesan')).toHaveCount(1)
  await susun(p, 'SIM-1001')
  await expect(setujui(p)).toHaveCount(0)
  await expect(p.getByText('Aplikasi tidak mengirim apa pun.')).toBeVisible()

  await p.getByRole('button', { name: 'Salin' }).click()
  await expect(p.getByRole('status').filter({ hasText: 'Surat disalin.' })).toBeVisible()
  const disalin = await p.evaluate(() => navigator.clipboard.readText())
  expect(disalin).toContain('Kepada: Layanan penjual Shopee')
  expect(disalin).toContain('Diminta kembali: Rp1.953.000')

  const unduhan = p.waitForEvent('download')
  await p.getByRole('button', { name: 'Unduh' }).click()
  expect((await unduhan).suggestedFilename()).toBe('surat-SIM-1001.txt')

  await p.getByRole('button', { name: 'Tandai terkirim' }).click()
  await expect(p.getByRole('region', { name: 'Surat' })).toContainText('Kamu tandai terkirim')
  await p.close()
})

const ulang = () => page.request.post('/api/ruang/contoh', { headers: { origin: 'http://localhost:4173' } })

async function versiBaruDiTabLain(narasi: string) {
  const lain = await page.context().newPage()
  await susun(lain, 'SIM-1001')
  await lain.getByLabel('Isi surat (bisa diubah)').fill(narasi)
  await lain.getByRole('button', { name: 'Simpan sebagai versi baru' }).click()
  await expect(lain.getByRole('status').filter({ hasText: 'Versi baru disimpan.' })).toBeVisible()
  await lain.close()
}

test('salin dan unduh tidak mengganti surat yang ditinjau', async () => {
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
  await ulang()
  await susun(page, 'SIM-1001')
  const kotak = page.getByLabel('Isi surat (bisa diubah)')
  const lama = await kotak.inputValue()
  const salin = async () => {
    await page.evaluate(() => navigator.clipboard.writeText(''))
    await page.getByRole('button', { name: 'Salin' }).click()
    await expect(page.getByRole('status').filter({ hasText: 'Surat disalin.' })).toBeVisible()
    // Salin yang memuat ulang akan mengganti teksnya sesudah kabar ini.
    await page.waitForLoadState('networkidle')
    await expect(kotak).toHaveValue(lama)
    expect(await page.evaluate(() => navigator.clipboard.readText())).toContain(lama)
  }

  await versiBaruDiTabLain('Mohon potongan retur ini ditinjau.')
  await salin()

  await setujui(page).click()
  await expect(page.getByRole('alert')).toContainText('Surat ini sudah diubah.')
  await salin()
  const unduhan = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Unduh' }).click()
  const berkas = await (await unduhan).createReadStream()
  expect(Buffer.concat(await berkas.toArray()).toString()).toContain(lama)
  await page.waitForLoadState('networkidle')
  await expect(kotak).toHaveValue(lama)
  await expect(page.getByRole('alert')).toContainText('Surat ini sudah diubah.')
  await expect(setujui(page)).toHaveAttribute('aria-disabled', 'true')
})

test('narasi yang mirip kepala surat tidak memecah surat di tempat salah', async () => {
  await ulang()
  await susun(page, 'SIM-1001')
  const kotak = page.getByLabel('Isi surat (bisa diubah)')
  await kotak.fill('Keberatan atas potongan')
  await page.getByRole('button', { name: 'Simpan sebagai versi baru' }).click()
  await expect(page.getByRole('status').filter({ hasText: 'Versi baru disimpan.' })).toBeVisible()
  const surat = page.getByRole('region', { name: 'Surat' })
  await expect(surat).toContainText('Perihal: Keberatan atas potongan, pesanan SIM-1001')
  await expect(surat.locator('.kertas > p').last()).toHaveText(/^Diminta kembali/)
})

test('tab kedua: surat ini sudah terkirim', async () => {
  const lain = await page.context().newPage()
  await susun(lain, 'SIM-1001')
  await susun(page, 'SIM-1001')
  await setujui(page).click()
  await expect(page.getByRole('region', { name: 'Surat' })).toContainText('Terkirim ke platform tiruan')
  await setujui(lain).click()
  await expect(lain.getByRole('alert')).toContainText('Surat ini sudah terkirim.')
  await expect(setujui(lain)).toHaveCount(0)
  await lain.close()
})

test('tidak ada pelanggaran CSP di halaman kasus', () => {
  expect(langgaran).toEqual([])
})
