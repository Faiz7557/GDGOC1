import type { Detail } from '../tipe'
import { tulisTanggal } from './DaftarKasus'
import { Rupiah } from './Rupiah'

export function Bukti({ k, sorot }: { k: Detail; sorot: boolean }) {
  return (
    <section aria-label="Bukti">
      <h2>Bukti</h2>
      <ol className="bukti">
        {k.bukti.map((b, i) => {
          const disorot = sorot && b.jenis !== 'foto' && b.rupiah !== null
          return (
            <li key={i} tabIndex={-1} aria-current={disorot || undefined}>
              {b.jenis === 'laporan' ? (
                <>
                  <p>
                    <strong>{b.kolom}</strong> <Rupiah nilai={b.rupiah!} />
                  </p>
                  {b.estimasi !== undefined && (
                    <p>
                      Dibayar <Rupiah nilai={b.aktual!} />, perkiraan <Rupiah nilai={b.estimasi} />
                    </p>
                  )}
                  {b.alasan && <p>{b.alasan}</p>}
                  <p className="bantu">
                    {b.laporan}, sheet {b.sheet}, baris {b.baris}
                    {b.tanggal && `, ${tulisTanggal(b.tanggal)}`}
                  </p>
                </>
              ) : b.jenis === 'pesan' ? (
                <>
                  <p className="bantu">Pesan {tulisTanggal(b.tanggal!)}</p>
                  <blockquote>{b.kutipan}</blockquote>
                </>
              ) : (
                <img
                  src={`/api/berkas/${b.berkas_id}`}
                  alt={b.foto === 'foto_timbangan' ? 'Foto timbangan' : 'Foto pendukung'}
                />
              )}
            </li>
          )
        })}
        <li>
          <p>{k.dasar.teks}</p>
          <p className="bantu">
            {k.dasar.sumber}, dicek {tulisTanggal(k.dasar.dicek)}
          </p>
          {k.dasar.tautan && (
            <a href={k.dasar.tautan} target="_blank" rel="noreferrer">
              Buka sumber aturan
            </a>
          )}
        </li>
      </ol>
    </section>
  )
}
