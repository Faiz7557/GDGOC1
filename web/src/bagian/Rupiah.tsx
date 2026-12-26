const angka = new Intl.NumberFormat('id-ID')

export function Rupiah({ nilai }: { nilai: number }) {
  return (
    <span className="rupiah">
      {nilai < 0 && '-'}Rp{angka.format(Math.abs(nilai))}
    </span>
  )
}
