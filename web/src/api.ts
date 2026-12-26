export class GalatApi extends Error {
  constructor(
    readonly kode: string,
    readonly pesan: string,
  ) {
    super(pesan)
  }
}

export async function api<T>(metode: string, rute: string, badan?: unknown): Promise<T> {
  let balasan: Response
  try {
    balasan = await fetch(`/api${rute}`, {
      method: metode,
      // 410 boleh di-cache peramban; tanpa ini "mulai lagi" terus mendapat jawaban lama.
      cache: 'no-store',
      headers: badan === undefined ? undefined : { 'content-type': 'application/json' },
      body: badan === undefined ? undefined : JSON.stringify(badan),
    })
  } catch {
    throw new GalatApi('jaringan', 'Tidak tersambung. Cek internet, lalu coba lagi.')
  }
  const isi = await balasan.json().catch(() => null)
  if (!balasan.ok || isi === null) {
    throw new GalatApi(isi?.kode ?? 'gangguan', isi?.pesan ?? 'Ada gangguan. Coba lagi.')
  }
  return isi as T
}
