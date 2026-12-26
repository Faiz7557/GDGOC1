import { expect, test, type Page } from '@playwright/test'

// `playwright.rekaman.config.ts` menyalakan server dengan AI rekaman; config biasa tanpa AI.
const AI = !!process.env.UJI_REKAMAN
const hanyaAi = () => test.skip(!AI, 'butuh AI_REKAMAN=1')

test.describe.configure({ mode: 'serial' })

let page: Page
const langgaran: string[] = []

test.beforeAll(async ({ browser }) => {
  page = await (await browser.newContext()).newPage()
  page.on('console', (m) => m.text().includes('Content Security Policy') && langgaran.push(m.text()))
  await page.goto('/')
  await page.getByRole('button', { name: 'Coba dengan toko contoh' }).click()
  await expect(page.getByTestId('bisa-ditagih')).toBeVisible()
})
test.afterAll(() => page.close())

const periksa = () => page.getByRole('button', { name: 'Periksa laporan', exact: true })
const jejak = () => page.getByRole('list', { name: 'Jejak agen' })
const langkah = () => jejak().getByRole('listitem')
const rencana = () => page.getByRole('list', { name: 'Rencana' }).getByRole('listitem')
const selesai = () => expect(langkah().filter({ hasText: /^Selesai/ })).toBeVisible()
const ev = (nama: string, data: object = {}) => `event: ${nama}\ndata: ${JSON.stringify(data)}\n\n`
const pertama = { nomor: 1, judul: 'Menyusun rencana', hasil: { teks: 'x' }, mode: 'ai', rencana: ['Cari potongan', 'Susun surat'] }

async function ulang() {
  await page.request.post('/api/ruang/contoh', { headers: { origin: 'http://localhost:4173' } })
  await page.goto('/')
  await expect(page.getByTestId('bisa-ditagih')).toBeVisible()
}

/** Balasan `lanjut` pertama ditiru: satu langkah lalu jeda, supaya keadaan setengah jalan bisa diperiksa. */
async function tahan(tunggu: number) {
  await page.route(
    '**/api/jalan/*/lanjut',
    (r) => r.fulfill({ contentType: 'text/event-stream', body: ev('langkah', pertama) + ev('lanjut', { tunggu }) }),
    { times: 1 },
  )
}

test('rencana muncul sebelum langkah', async () => {
  hanyaAi()
  await ulang()
  await tahan(3)
  await periksa().click()
  await expect(rencana()).toHaveText(['Cari potongan', 'Susun surat'])
  await expect(langkah()).toHaveCount(1)
  const atas = (await rencana().first().boundingBox())!.y
  expect(atas).toBeLessThan((await langkah().first().boundingBox())!.y)
  // Hitungan mundur terlihat, tetapi yang dibacakan hanya kalimat awalnya.
  const hitung = page.getByText(/AI menunggu giliran, lanjut dalam \d detik/)
  await expect(hitung.filter({ hasText: 'dalam 2 detik' })).toHaveAttribute('aria-hidden', 'true')
  await expect(page.getByRole('status').filter({ hasText: 'AI menunggu giliran' })).toContainText('dalam 3 detik')
  await selesai()
  await expect(rencana()).toHaveText(['Cari potongan', 'Susun surat', 'Rangkum hasilnya'])
  await expect(page.getByText(/AI menunggu giliran/)).toHaveCount(0)
})

test('muat ulang halaman saat agen bekerja', async () => {
  hanyaAi()
  await ulang()
  await tahan(30)
  await periksa().click()
  await expect(langkah()).toHaveCount(1)

  const panggilan: string[] = []
  page.on('request', (r) => r.method() === 'POST' && panggilan.push(new URL(r.url()).pathname))
  // Server belum punya langkah (balasan pertamanya ditiru), jadi riwayatnya ditiru juga.
  await page.route('**/api/jalan/*', async (r) => {
    const j = await (await r.fetch()).json()
    await r.fulfill({ json: { ...j, rencana: pertama.rencana, langkah: [pertama] } })
  }, { times: 1 })
  await page.reload()
  await expect(page.getByText('Melanjutkan dari langkah 2.')).toBeVisible()
  await selesai()
  expect(panggilan).toEqual([expect.stringMatching(/^\/api\/jalan\/.+\/lanjut$/)])
  page.removeAllListeners('request')
})

test('jaringan putus di tengah', async () => {
  hanyaAi()
  await ulang()
  await tahan(1)
  await periksa().click()
  await expect(langkah()).toHaveCount(1)
  await page.context().setOffline(true)
  const lanjut = page.getByRole('button', { name: 'Lanjutkan' })
  await expect(page.getByText('Sambungan terputus.')).toBeVisible()
  await expect(lanjut).toBeVisible()
  await expect(langkah()).toHaveCount(1)
  await page.context().setOffline(false)
  await lanjut.click()
  await selesai()

  // Putus sebentar: tersambung sendiri.
  await ulang()
  await tahan(1)
  await periksa().click()
  await expect(langkah()).toHaveCount(1)
  await page.context().setOffline(true)
  await page.waitForEvent('requestfailed')
  await page.context().setOffline(false)
  await expect(page.getByText('Tersambung lagi, melanjutkan dari langkah 2.')).toBeVisible()
  await selesai()
})

test('mode tanpa AI diberi label', async () => {
  test.skip(AI, 'butuh AI_AKTIF=0')
  await expect(page.getByText('Mode tanpa AI')).toBeVisible()
  await periksa().click()
  await selesai()
  await expect(langkah().first()).toContainText('Menyusun rencana')
  await expect(rencana()).toHaveCount(5)
})

test('pemeriksaan yang diganti dikatakan apa adanya', async () => {
  await ulang()
  await page.route(
    '**/api/jalan/*/lanjut',
    (r) =>
      r.fulfill({
        contentType: 'text/event-stream',
        body: ev('galat', { kode: 'jalan_diganti', pesan: 'Pemeriksaan ini diganti yang lebih baru.' }),
      }),
    { times: 1 },
  )
  await periksa().click()
  await expect(page.getByRole('alert')).toContainText('Pemeriksaan ini diganti yang lebih baru.')
  await page.getByRole('button', { name: 'Muat keadaan terbaru' }).click()
  await expect(page.getByRole('alert')).toHaveCount(0)
})

for (const [lebar, tinggi] of [[360, 640], [1280, 800]]) {
  test(`alur penuh sampai uang kembali, ${lebar} px`, async () => {
    await page.setViewportSize({ width: lebar, height: tinggi })
    await ulang()
    await periksa().click()
    await selesai()
    await expect(page.getByTestId('bisa-ditagih')).toBeInViewport()
    await page.getByRole('link', { name: 'SIM-1001' }).click()

    const simulasi = page.getByRole('region', { name: 'Simulasi' })
    const judul = page.getByRole('heading', { level: 1 })
    const setujui = async () => {
      await page.getByRole('button', { name: 'Setujui dan kirim' }).click()
      await expect(judul).toContainText('Terkirim')
    }
    const maju = async (hari: string) => {
      await simulasi.getByLabel('Maju berapa hari kerja').fill(hari)
      const balasan = page.waitForResponse('**/api/simulasi/maju')
      await simulasi.getByRole('button', { name: 'Majukan' }).click()
      await balasan
      await expect(simulasi.getByRole('button', { name: 'Majukan' })).toHaveAttribute('aria-disabled', 'false')
    }
    await setujui()
    await maju('14')
    await expect(judul).toContainText('Terkirim')
    await maju('1')
    await expect(judul).toContainText('Platform diam')
    await expect(page.getByRole('link', { name: 'Unduh berkas sengketa' })).toBeVisible()
    await expect(page.getByText(/tidak mengirim apa pun ke Kemendag.*bukan nasihat hukum/)).toBeVisible()
    const unduhan = page.waitForEvent('download')
    await page.getByRole('link', { name: 'Unduh berkas sengketa' }).click()
    expect((await unduhan).suggestedFilename()).toContain('SIM-1001')

    await page.getByRole('button', { name: 'Buat surat lanjutan' }).click()
    await setujui()
    await simulasi.getByRole('button', { name: 'Balas: setuju' }).click()
    await expect(page.getByRole('region', { name: 'Pertanyaan' })).toBeInViewport()
    // Tanpa Gemini (juga dengan rekaman) arti balasan ditanyakan ke penjual.
    await page.getByRole('region', { name: 'Pertanyaan' }).getByRole('button', { name: 'Disetujui', exact: true }).click()
    await expect(judul).toContainText('Platform setuju')
    await simulasi.getByRole('button', { name: 'Cairkan dananya' }).click()
    await expect(judul).toContainText('Uang kembali')
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0)
    await page.setViewportSize({ width: 1280, height: 800 })
  })
}

test('langkah baru diumumkan pembaca layar', async () => {
  await ulang()
  // Wadahnya sudah ada dan kosong sebelum langkah pertama; kalau tidak, pembaca layar melewatkannya.
  await expect(page.locator('ol[aria-label="Jejak agen"][aria-live="polite"]')).toBeAttached()
  await expect(langkah()).toHaveCount(0)
  await periksa().click()
  await selesai()
  await expect(page.locator('[aria-live="polite"] > li').first()).toBeVisible()
})

test('mengulang toko contoh saat memeriksa membuang jejaknya', async () => {
  await ulang()
  await tahan(30)
  await periksa().click()
  await expect(langkah()).toHaveCount(1)
  await page.locator('summary', { hasText: 'Menu' }).click()
  await page.getByRole('button', { name: 'Ulang toko contoh' }).click()
  await expect(langkah()).toHaveCount(0)
  await expect(page.getByText(/AI menunggu giliran/)).toHaveCount(0)
  await expect(periksa()).toHaveAttribute('aria-disabled', 'false')
})

test('balasan yang menggantung ditanyakan saat terkirim', async () => {
  const dikirim: unknown[] = []
  let cara = 'pilih_kasus'
  await page.route(/\/api\/(kasus|keputusan)/, (r) => {
    const q = r.request()
    if (q.method() === 'POST') dikirim.push([new URL(q.url()).pathname, q.postDataJSON()])
    return r.fulfill({
      json: {
        id: 'x', jenis: 'banding_menang', nomor_pesanan: 'SIM-2000', status: 'terkirim', nominal: 1000, bukti: [],
        dasar: { teks: 'd', sumber: 's', tautan: null, dicek: '2026-12-26' },
        pertanyaan: { teks: `Pertanyaan ${cara}`, cara, keputusan_id: 'kp', kutipan: 'q', tanggal: '2026-12-01' },
        surat: null, catatan: null,
      },
    })
  })
  const tanya = page.getByRole('region', { name: 'Pertanyaan' })
  await page.goto('/#kasus/x')
  await tanya.getByRole('button', { name: 'Untuk tagihan ini' }).click()
  cara = 'pilih_arti_balasan'
  await page.reload()
  await tanya.getByRole('button', { name: 'Ditolak' }).click()
  await expect.poll(() => dikirim).toEqual([
    ['/api/kasus/x/jawab', { balasan_ini: true }],
    ['/api/keputusan/kp/koreksi', { jenis: expect.stringMatching(/_ditolak$/), nominal: null, nomor_pesanan: null }],
  ])
  await page.unroute(/\/api\/(kasus|keputusan)/)
})

test('panel simulasi tidak ada di ruang sendiri', async () => {
  await page.goto('/')
  await expect(page.getByRole('region', { name: 'Simulasi' })).toBeVisible()
  await page.route('**/api/ruang', async (r) => r.fulfill({ json: { ...(await (await r.fetch()).json()), mode: 'sendiri' } }))
  await page.reload()
  await expect(page.getByTestId('bisa-ditagih')).toBeVisible()
  await expect(page.getByRole('region', { name: 'Simulasi' })).toHaveCount(0)
  await page.unroute('**/api/ruang')
  expect(langgaran).toEqual([])
})
