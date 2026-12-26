import type { NilaiStatus } from '../tipe'

const LABEL: Record<NilaiStatus, string> = {
  ditahan: 'Butuh jawabanmu',
  menunggu: 'Menunggu janji',
  tidak_ditagih: 'Potongan sah',
  siap: 'Siap ditinjau',
  disetujui: 'Disetujui',
  terkirim: 'Terkirim',
  tanpa_jawaban: 'Platform diam',
  dijanjikan: 'Platform setuju',
  ditolak_platform: 'Ditolak platform',
  kembali: 'Uang kembali',
  ditutup: 'Ditutup',
}

export function Status({ nilai }: { nilai: NilaiStatus }) {
  return <span className={`status status-${nilai}`}>{LABEL[nilai]}</span>
}
