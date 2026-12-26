export class GalatApi extends Error {
  constructor(
    readonly kode: string,
    readonly pesan: string,
  ) {
    super(pesan)
  }
}

export function galatDari(isi: any) {
  // Cookie yang hilang ditangani sama dengan data yang dihapus: layar depan, lalu mulai lagi.
  const kode = isi?.sesi_hilang ? 'ruang_dihapus' : (isi?.kode ?? 'gangguan')
  return new GalatApi(kode, isi?.pesan ?? 'Ada gangguan. Coba lagi.')
}

export async function api<T>(metode: string, rute: string, badan?: unknown): Promise<T> {
  const json = badan !== undefined && !(badan instanceof FormData)
  let balasan: Response
  try {
    balasan = await fetch(`/api${rute}`, {
      method: metode,
      // 410 boleh di-cache peramban; tanpa ini "mulai lagi" terus mendapat jawaban lama.
      cache: 'no-store',
      headers: json ? { 'content-type': 'application/json' } : undefined,
      body: json ? JSON.stringify(badan) : (badan as FormData | undefined),
    })
  } catch {
    throw new GalatApi('jaringan', 'Tidak tersambung. Cek internet, lalu coba lagi.')
  }
  const isi = await balasan.json().catch(() => null)
  if (!balasan.ok || isi === null) {
    throw galatDari(isi)
  }
  return isi as T
}
