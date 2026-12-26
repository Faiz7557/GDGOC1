import { expect, test, type Page } from '@playwright/test'

// Keadaan yang belum bisa dibuat server contoh; semua /api ditiru, jadi tidak memakan jatah ruang.
const narasi = 'Mohon potongan ini ditinjau.'
const surat = (ubah: object = {}) => ({
  id: 's',
  versi: 1,
  narasi,
  isi: `Kepada: Platform tiruan\nPerihal: uji\n\n${narasi}\n\nDiminta kembali: Rp1.000\n`,
  nominal: 1000,
  sidik: 'ab',
  cara: 'platform_tiruan',
  batas_tanggapan: '2027-01-19',
  kiriman: null,
  ...ubah,
})
const kiriman = { cara: 'platform_tiruan', tanggal: '2026-12-01', batas_tanggapan: '2026-12-21' }
const kasus = (ubah: object = {}) => ({
  id: 'x',
  jenis: 'banding_menang',
  nomor_pesanan: 'SIM-2000',
  status: 'siap',
  nominal: 1000,
  jalur: null,
  butuh: null,
  catatan: null,
  bukti: [] as object[],
  dasar: { teks: 'd', sumber: 's', tautan: null, dicek: '2026-12-26' },
  pertanyaan: null as object | null,
  surat: surat() as object | null,
  ...ubah,
})
const ringkasan = (ubah: object = {}) => ({
  jumlah_pesanan: 1,
  angka: { bisa_ditagih: 0, sedang_ditagih: 0, kembali: 0, butuh_jawaban: 0 },
  kasus: [] as object[],
  jalan: null as object | null,
  mode: 'contoh',
  mode_ai: false,
  hari_ini: '2026-12-28',
  ...ubah,
})

type Balas = { status?: number; json?: unknown; body?: string }
type Tiruan = {
  kasus: () => object
  ringkasan?: () => object
  post?: (rute: string, badan: string) => Balas | Promise<Balas>
}

async function buka(page: Page, t: Tiruan) {
  const dikirim: [string, string][] = []
  await page.route('**/api/**', async (r) => {
    const q = r.request()
    const rute = new URL(q.url()).pathname.slice(4)
    if (q.method() === 'GET') return r.fulfill({ json: rute === '/ruang' ? (t.ringkasan?.() ?? ringkasan()) : t.kasus() })
    dikirim.push([rute, q.postData() ?? ''])
    return r.fulfill((await t.post?.(rute, q.postData() ?? '')) ?? { json: {} })
  })
  await page.goto('/#kasus/x')
  await expect(page.getByRole('heading', { level: 1 })).toContainText('SIM-2000')
  return dikirim
}

const sse = (...e: [string, object][]) => ({
  body: e.map(([n, d]) => `event: ${n}\ndata: ${JSON.stringify(d)}\n\n`).join(''),
})
const kabar = (page: Page, teks: string | RegExp) => page.getByRole('status').filter({ hasText: teks })
const tombol = (page: Page, name: string) => page.getByRole('button', { name, exact: true })

for (const [jalur, awal, klik, cara] of [
  ['ajukan lagi', kasus({ status: 'ditolak_platform', surat: surat({ kiriman }) }), 'Ajukan lagi', 'platform_tiruan'],
  [
    'sudah dilampirkan',
    kasus({
      status: 'ditahan',
      butuh: 'bukti_platform',
      pertanyaan: { teks: 'Platform meminta bukti tambahan:', cara: 'unggah_foto_lalu_tandai' },
      bukti: [{ jenis: 'foto', foto: 'lainnya', berkas_id: 'f' }],
      surat: surat({ kiriman, cara: 'sendiri' }),
    }),
    'Sudah saya lampirkan',
    'sendiri',
  ],
] as const) {
  test(`surat sudah terkirim lalu siap lagi (${jalur}) menawarkan surat lanjutan`, async ({ page }) => {
    let k: object = awal
    const dikirim = await buka(page, {
      kasus: () => k,
      post: () => {
        k = kasus({ surat: surat({ kiriman, cara }) })
        return { json: {} }
      },
    })
    await tombol(page, klik).click()
    await expect(tombol(page, 'Buat surat lanjutan')).toBeVisible()
    await expect(page.getByRole('region', { name: 'Ringkasan izin' })).toHaveCount(0)
    for (const nama of ['Salin', 'Unduh', 'Tandai terkirim', 'Setujui dan kirim']) {
      await expect(tombol(page, nama)).toHaveCount(0)
    }
    await expect(page.getByRole('region', { name: 'Surat' }).getByRole('textbox')).toHaveCount(0)
    await expect(tombol(page, 'Jangan tagih')).toBeVisible()
    await tombol(page, 'Buat surat lanjutan').click()
    await expect.poll(() => dikirim.at(-1)).toEqual(['/kasus/x/surat', JSON.stringify({ narasi })])
  })
}

test('mode AI menjelaskan pemeriksaan penuh dan mengabarkan hasilnya', async ({ page }) => {
  await buka(page, {
    kasus: () => kasus({ surat: null }),
    ringkasan: () => ringkasan({ mode_ai: true }),
    post: (rute) => (rute === '/jalan' ? { json: { id: 'j' } } : sse(['selesai', {}])),
  })
  await expect(page.getByText('AI memeriksa semua kasus, bukan hanya ini, dan memakai jatah harian.')).toBeVisible()
  await tombol(page, 'Periksa laporan dan susun surat').click()
  await expect(kabar(page, 'surat untuk kasus ini belum tersusun')).toBeVisible()
})

test('jalan yang masih berjalan dilanjutkan, bukan mulai baru; jeda AI diberitahukan', async ({ page }) => {
  let lepas = () => {}
  const tahan = new Promise<void>((r) => (lepas = r))
  let kali = 0
  const dikirim = await buka(page, {
    kasus: () => kasus({ surat: null }),
    ringkasan: () => ringkasan({ mode_ai: true, jalan: { id: 'lama', jenis: 'periksa', status: 'jalan' } }),
    post: async () => {
      if (!kali++) return sse(['lanjut', { tunggu: 3 }])
      await tahan
      return sse(['selesai', {}])
    },
  })
  await tombol(page, 'Lanjutkan').click()
  await expect(kabar(page, 'AI menunggu giliran, lanjut dalam 3 detik')).toBeVisible()
  lepas()
  await expect(kabar(page, 'belum tersusun')).toBeVisible()
  expect(dikirim.map((d) => d[0])).toEqual(['/jalan/lama/lanjut', '/jalan/lama/lanjut'])
})

test('menyusun surat dibatalkan saat pindah layar', async ({ page }) => {
  await buka(page, {
    kasus: () => kasus({ surat: null }),
    post: (rute) => (rute === '/jalan' ? { json: { id: 'j' } } : new Promise<Balas>(() => {})),
  })
  const putus = page.waitForEvent('requestfailed', { predicate: (r) => r.url().endsWith('/lanjut'), timeout: 5000 })
  const mulai = page.waitForRequest('**/lanjut')
  await tombol(page, 'Susun surat').click()
  await mulai
  await page.getByRole('link', { name: 'Meja kerja' }).click()
  await putus
})

test('jalan kirim diambil dari ringkasan terbaru', async ({ page }) => {
  let kali = 0
  await buka(page, {
    kasus: () => kasus({ status: 'disetujui' }),
    ringkasan: () =>
      ringkasan({
        kasus: [{ id: 'x', status: 'disetujui' }],
        jalan: kali++ ? { id: 'kirim-baru', jenis: 'kirim', status: 'jalan' } : null,
      }),
  })
  await expect(tombol(page, 'Lanjutkan')).toBeVisible()
})

const tanya = (cara: string, ubah: object = {}) =>
  kasus({ status: 'ditahan', jenis: 'klaim_belum_cair', nominal: null, surat: null, pertanyaan: { teks: 'T', cara, ...ubah } })

test('nominal memakai keputusan dari pertanyaan bila ada', async ({ page }) => {
  const dikirim = await buka(page, { kasus: () => tanya('isi_angka', { keputusan_id: 'kq' }) })
  await page.getByLabel('Rupiah yang disetujui').fill('5000')
  await tombol(page, 'Simpan angka').click()
  await expect
    .poll(() => dikirim[0])
    .toEqual(['/keputusan/kq/koreksi', '{"jenis":"klaim_disetujui","nominal":5000,"nomor_pesanan":null}'])
})

test('nominal tanpa keputusan mengarahkan ke halaman Data', async ({ page }) => {
  await buka(page, { kasus: () => tanya('isi_angka') })
  await expect(page.getByText('Pesan persetujuannya tidak ditemukan.')).toBeVisible()
  await expect(page.getByRole('region', { name: 'Pertanyaan' }).getByRole('link', { name: 'Data' })).toBeVisible()
})

test('peringatan unggah laporan ditampilkan', async ({ page }) => {
  await buka(page, {
    kasus: () => tanya('unggah_laporan'),
    post: () => ({ json: { peringatan: [{ pesan: 'UJI total tidak cocok.' }] } }),
  })
  await page.getByLabel('Berkas laporan (.xlsx)').setInputFiles('../contoh/pesanan.xlsx')
  await expect(kabar(page, 'UJI total tidak cocok.')).toBeVisible()
})

test('tanggal kirim yang ditolak dijelaskan sebabnya', async ({ page }) => {
  await buka(page, {
    kasus: () => kasus({ surat: surat({ cara: 'sendiri' }) }),
    post: () => ({ status: 400, json: { kode: 'masukan_salah', pesan: 'Isian belum benar.' } }),
  })
  await tombol(page, 'Tandai terkirim').click()
  await expect(page.getByRole('alert')).toContainText('tidak boleh sebelum surat ini disusun')
})

for (const modeAi of [true, false]) {
  test(`kotak tempel di layar kasus, mode AI ${modeAi}: pemberitahuan privasi`, async ({ page }) => {
    await buka(page, { kasus: () => tanya('tempel_pesan'), ringkasan: () => ringkasan({ mode_ai: modeAi }) })
    const region = page.getByRole('region', { name: 'Pertanyaan' })
    await expect(region).toContainText('Jangan tempel data pribadi pembeli.')
    await expect(region.getByText('Semua pesan, gambar, dan rincian pesanan yang diperiksa dibaca Gemini')).toHaveCount(
      modeAi ? 1 : 0,
    )
  })
}
