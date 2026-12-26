import { expect, test, type Page } from '@playwright/test'

// `playwright.rekaman.config.ts` menyalakan server dengan AI rekaman; config biasa tanpa AI.
const AI = !!process.env.UJI_REKAMAN
const hanyaAi = () => test.skip(!AI, 'butuh AI_REKAMAN=1')

test.describe.configure({ mode: 'serial' })

let page: Page
const langgaran: string[] = []

const asal = { headers: { origin: 'http://localhost:4173' } }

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

/** `lanjut` berikutnya diteruskan ke server asli, lalu badan balasannya dipotong sesudah `n` langkah. */
async function potong(n: number, ekor = '') {
  await page.route(
    '**/api/jalan/*/lanjut',
    async (r) => {
      const badan = await (await r.fetch()).text()
      const utuh = badan.split('\n\n').filter((b) => b.startsWith('event: langkah'))
      await r.fulfill({
        contentType: 'text/event-stream',
        body: utuh.slice(0, n).map((b) => `${b}\n\n`).join('') + ekor,
      })
    },
    { times: 1 },
  )
}

async function tunda(ms: number) {
  await page.route(
    '**/api/jalan/*/lanjut',
    async (r) => {
      await new Promise((ok) => setTimeout(ok, ms))
      await r.continue()
    },
    { times: 1 },
  )
}

const idJalan = async () => (await (await page.request.get('/api/ruang')).json()).jalan.id as string

/** Daftar di layar harus persis riwayat server: nomor urut, tanpa hilang dan tanpa ganda. */
async function samaDenganServer() {
  const j = await (await page.request.get(`/api/jalan/${await idJalan()}`)).json()
  expect(j.status).toBe('selesai')
  await expect(langkah().locator('strong')).toHaveText(j.langkah.map((l: { judul: string }) => l.judul))
  return j.langkah.length as number
}

test('muat ulang halaman saat agen bekerja', async () => {
  await ulang()
  await potong(1, ev('lanjut', { tunggu: 30 }))
  await periksa().click()
  await expect(langkah()).toHaveCount(1)

  const panggilan: string[] = []
  page.on('request', (r) => r.method() === 'POST' && panggilan.push(new URL(r.url()).pathname))
  await tunda(1500)
  // Balasan yang dipotong sudah dijalankan server sampai habis; status `jalan` sesaat sebelum itu ditiru.
  await page.route(
    '**/api/ruang',
    async (r) => {
      const d = await (await r.fetch()).json()
      await r.fulfill({ json: { ...d, jalan_periksa: { ...d.jalan_periksa, status: 'jalan' } } })
    },
    { times: 1 },
  )
  await page.reload()
  await expect(page.getByText(/Melanjutkan dari langkah \d+\./)).toBeVisible()
  await expect(page.getByText('Sedang dikerjakan…')).toBeVisible()
  // Kabar dan tanda itu hilang begitu selesai.
  await expect(page.getByText(/Melanjutkan dari langkah/)).toHaveCount(0)
  await expect(page.getByText('Sedang dikerjakan…')).toHaveCount(0)
  await samaDenganServer()
  expect(panggilan).toEqual([expect.stringMatching(/^\/api\/jalan\/.+\/lanjut$/)])
  page.removeAllListeners('request')
})

test('jaringan putus di tengah', async () => {
  await ulang()
  await potong(1, ev('lanjut', { tunggu: 1 }))
  await periksa().click()
  await expect(langkah()).toHaveCount(1)
  await page.context().setOffline(true)
  await expect(page.getByText('Sambungan terputus.')).toBeVisible()
  await expect(langkah()).toHaveCount(1)
  await page.context().setOffline(false)
  await page.getByRole('button', { name: 'Lanjutkan' }).click()
  await selesai()
  await samaDenganServer()
})

test('tersambung sendiri: langkah yang hilang dibaca lagi', async () => {
  await ulang()
  // Aliran habis tanpa penutup: dua langkah pertama sampai, sisanya sudah tersimpan di server.
  // Balasan sambungan ulangnya ditahan sebentar supaya kabarnya sempat terlihat. Rute terakhir dipakai dulu.
  await page.route(
    '**/api/jalan/*/lanjut',
    (r) => r.fulfill({ contentType: 'text/event-stream', body: ev('lanjut', { tunggu: 2 }) }),
    { times: 1 },
  )
  await potong(2)
  await periksa().click()
  await expect(page.getByText(/Tersambung lagi, melanjutkan dari langkah \d+\./)).toBeVisible()
  await selesai()
  await expect(page.getByText(/Tersambung lagi|Sambungan terputus/)).toHaveCount(0)
  await samaDenganServer()
})

test('server masih memegang giliran bukan sambungan terputus', async () => {
  await ulang()
  await page.route(
    '**/api/jalan/*/lanjut',
    (r) => r.fulfill({ status: 409, json: { kode: 'agen_sedang_jalan', pesan: 'AI masih bekerja.' } }),
    { times: 4 },
  )
  await periksa().click()
  await expect(page.getByText('AI masih bekerja, ditunggu dulu.')).toBeVisible()
  await expect(page.getByText('Sambungan terputus.')).toHaveCount(0)
  await selesai()
  await samaDenganServer()
})

test('mode tanpa AI diberi label', async () => {
  test.skip(AI, 'butuh AI_AKTIF=0')
  await expect(page.getByText('Mode tanpa AI')).toBeVisible()
  await periksa().click()
  await selesai()
  await expect(langkah().first()).toContainText('Menyusun rencana')
  await expect(rencana()).toHaveCount(5)
})

for (const tuntas of [false, true]) {
  test(`pemeriksaan diganti yang ${tuntas ? 'sudah selesai' : 'masih berjalan'}: menunggu tombol`, async () => {
    await ulang()
    let baru = ''
    // Jalan kedua sungguhan dibuat sebelum `lanjut` pertama sampai, seperti tab lain.
    await page.route(
      '**/api/jalan/*/lanjut',
      async (r) => {
        baru = (await (await page.request.post('/api/jalan', { ...asal, data: {} })).json()).id
        if (tuntas) {
          let teks = ''
          while (!teks.includes('event: selesai')) teks = await (await page.request.post(`/api/jalan/${baru}/lanjut`, asal)).text()
        }
        await r.continue()
      },
      { times: 1 },
    )
    const panggilan: string[] = []
    await periksa().click()
    await expect(page.getByRole('alert')).toContainText('Pemeriksaan ini diganti yang lebih baru.')
    page.on('request', (r) => r.url().includes('/api/') && panggilan.push(r.url()))
    await page.waitForTimeout(1000)
    expect(panggilan).toEqual([])
    await expect(langkah()).toHaveCount(0)
    await page.getByRole('button', { name: 'Muat keadaan terbaru' }).click()
    await expect(page.getByRole('alert')).toHaveCount(0)
    await selesai()
    expect(await idJalan()).toBe(baru)
    await samaDenganServer()
    page.removeAllListeners('request')
  })
}

test('aliran kirim terpotong: jejak di halaman kasus tetap utuh', async () => {
  await ulang()
  await periksa().click()
  await selesai()
  await page.getByRole('link', { name: 'SIM-1001' }).click()
  const susun = page.getByRole('button', { name: /susun surat/i })
  const setuju = page.getByRole('button', { name: 'Setujui dan kirim' })
  await expect(susun.or(setuju)).toBeVisible()
  if (await susun.isVisible()) await susun.click()
  await potong(0)
  await setuju.click()
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Terkirim')
  await expect(jejak().getByRole('listitem')).toHaveText([/^Mengirim surat/, /^Selesai/])
})

test('sesudah surat dikirim, meja kerja tetap menampilkan jejak pemeriksaan', async () => {
  await page.goto('/')
  await expect(page.getByTestId('bisa-ditagih')).toBeVisible()
  await expect(langkah().first()).toContainText('Menyusun rencana')
  await selesai()
})

test('galat simulasi tampil di panelnya', async () => {
  await page.goto('/')
  const simulasi = page.getByRole('region', { name: 'Simulasi' })
  await page.route('**/api/simulasi/maju', (r) => r.fulfill({ status: 409, json: { kode: 'status_tidak_sah', pesan: 'Belum bisa maju.' } }), { times: 1 })
  await simulasi.getByRole('button', { name: 'Majukan' }).click()
  await expect(simulasi.getByRole('alert')).toHaveText('Belum bisa maju.')
  await simulasi.getByRole('button', { name: 'Majukan' }).click()
  await expect(simulasi.getByRole('status')).toContainText('Hari ini sekarang')
  await expect(simulasi.getByRole('alert')).toHaveCount(0)
})

test('ruang terhapus saat memeriksa kembali ke layar pertama', async () => {
  await ulang()
  await potong(9, ev('selesai'))
  // GET pertama (sesudah POST /jalan) lolos; yang kedua, sesudah selesai, menjawab ruang terhapus.
  let ke = 0
  await page.route('**/api/ruang', (r) =>
    ke++ ? r.fulfill({ status: 410, json: { kode: 'ruang_dihapus', pesan: 'Data ini sudah dihapus otomatis.' } }) : r.continue(),
  )
  await periksa().click()
  await expect(page.getByRole('button', { name: 'Coba dengan toko contoh' })).toBeVisible()
  await page.unroute('**/api/ruang')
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
    await expect(page.getByRole('button', { name: 'Unduh berkas sengketa' })).toBeVisible()
    await expect(page.getByText(/tidak mengirim apa pun ke Kemendag.*bukan nasihat hukum/)).toBeVisible()
    const unduhan = page.waitForEvent('download')
    await page.route('**/berkas-sengketa', (r) => r.fulfill({ status: 500, json: { kode: 'gangguan', pesan: 'Berkas gagal dibuat.' } }), { times: 1 })
    await page.getByRole('button', { name: 'Unduh berkas sengketa' }).click()
    await expect(page.getByRole('alert')).toContainText('Berkas gagal dibuat.')
    await page.getByRole('button', { name: 'Unduh berkas sengketa' }).click()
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
  const umum = page.getByTestId('pengumuman')
  await expect(umum).toHaveAttribute('aria-live', 'polite')
  await expect(umum).toBeEmpty()
  await expect(page.locator('ol[aria-live]')).toHaveCount(0)
  await periksa().click()
  await selesai()
  await expect(umum.locator('p')).toHaveCount(await langkah().count())
  // Riwayat yang dimuat ulang tidak dibacakan.
  await page.reload()
  await selesai()
  await expect(umum).toBeEmpty()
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
        surat: {
          id: 's', versi: 1, narasi: 'n', isi: 'isi', nominal: 1000, sidik: 'x', cara: 'platform_tiruan',
          batas_tanggapan: '2027-01-19', kiriman: { cara: 'platform_tiruan', tanggal: '2026-12-28', batas_tanggapan: '2027-01-19' },
        },
        catatan: null,
      },
    })
  })
  const tanya = page.getByRole('region', { name: 'Pertanyaan' })
  await page.goto('/#kasus/x')
  await expect(page.getByRole('button', { name: 'Cairkan dananya' })).toBeVisible()
  await expect(page.getByRole('button', { name: /^Balas:/ })).toHaveCount(0)
  await tanya.getByRole('button', { name: 'Untuk tagihan ini', exact: true }).click()
  await tanya.getByRole('button', { name: 'Bukan untuk tagihan ini' }).click()
  cara = 'pilih_arti_balasan'
  await page.reload()
  await tanya.getByRole('button', { name: 'Ditolak' }).click()
  await expect.poll(() => dikirim).toEqual([
    ['/api/kasus/x/jawab', { balasan_ini: true, keputusan_id: 'kp' }],
    ['/api/kasus/x/jawab', { balasan_ini: false, keputusan_id: 'kp' }],
    ['/api/keputusan/kp/koreksi', { jenis: 'keberatan_ditolak', nominal: null, nomor_pesanan: null }],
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
