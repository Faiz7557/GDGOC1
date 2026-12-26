#!/usr/bin/env bash
# Alur gerbang M2 lewat HTTP terhadap server yang sudah jalan (`cargo run --bin lokal`).
# Bisa dengan AI_AKTIF=0 maupun 1. Butuh curl dan node. BASIS=http://127.0.0.1:3000
# WAJIB_AI=1: gagal bila AI tidak benar-benar mengerjakannya.
set -euo pipefail

BASIS=${BASIS:-http://127.0.0.1:3000}
NARASI="Mohon potongan ini ditinjau dan dananya dikembalikan. Terima kasih."
WAJIB_AI=${WAJIB_AI:-0}
COOKIE=""
ISI=""
PANGGILAN=0

gagal() {
  echo "GAGAL: $*" >&2
  exit 1
}

# minta METODE RUTE [BADAN]: balasan di $ISI; selain 200 berhenti.
minta() {
  local jawab kode
  jawab=$(curl -sS -m 200 -X "$1" "$BASIS$2" -H "Origin: $BASIS" -H "Cookie: $COOKIE" \
    ${3:+-H "Content-Type: application/json" --data "$3"} -w '\n%{http_code}')
  kode=${jawab##*$'\n'}
  ISI=${jawab%$'\n'*}
  [ "$kode" = 200 ] || gagal "$1 $2 -> $kode $ISI"
}

# ambil EKSPRESI: nilai dari JSON $ISI (nama `d`); kosong bila tidak ada.
ambil() {
  printf '%s' "$ISI" | node -e '
    const d = JSON.parse(require("fs").readFileSync(0, "utf8"))
    const v = eval(process.argv[1])
    process.stdout.write(v == null ? "" : String(v))' "$1"
}

# Panggil lanjut sampai selesai; hormati jeda kuota.
jalankan() {
  local i acara data jeda
  for i in $(seq 1 60); do
    minta POST "/api/jalan/$1/lanjut"
    PANGGILAN=$((PANGGILAN + 1))
    acara=$(printf '%s\n' "$ISI" | sed -n 's/^event: //p' | tail -n 1)
    data=$(printf '%s\n' "$ISI" | sed -n 's/^data: //p' | tail -n 1)
    case $acara in
      selesai)
        minta GET "/api/jalan/$1"
        [ "$WAJIB_AI" != 1 ] || [ "$(ambil d.mode)" = ai ] || gagal "jalan $1 memakai mode $(ambil d.mode)"
        return 0
        ;;
      lanjut)
        jeda=$(printf '%s' "$data" | sed -n 's/.*"tunggu":\([0-9]*\).*/\1/p')
        [ -z "$jeda" ] || { echo "  menunggu kuota $jeda detik"; sleep "$jeda"; }
        ;;
      *) gagal "jalan $1: $acara $data" ;;
    esac
  done
  gagal "jalan $1 tidak selesai"
}

id_kasus() {
  minta GET /api/ruang
  local id
  id=$(ambil "d.kasus.find(k => k.nomor_pesanan === '$1')?.id")
  [ -n "$id" ] || gagal "kasus $1 tidak ada"
  printf '%s' "$id"
}

sama() {
  [ "$2" = "$3" ] || gagal "$1: $2, seharusnya $3"
}

pastikan() {
  minta GET "/api/kasus/$1"
  local status
  status=$(ambil d.status)
  [ "$status" = "$2" ] || gagal "kasus $1: status $status, seharusnya $2"
  echo "  status $status"
}

# setujui ID NOMINAL VERSI JENIS: surat terbaru (disusun dulu bila perlu), lalu kirim.
setujui() {
  minta GET "/api/kasus/$1"
  if [ "$(ambil d.status)" != siap ] || [ -z "$(ambil d.surat?.id)" ]; then
    minta POST "/api/kasus/$1/surat" "{\"narasi\":\"$NARASI\"}"
  fi
  local badan
  badan=$(ambil 'JSON.stringify({surat_id: d.surat.id, sidik: d.surat.sidik})')
  echo "  surat versi $(ambil d.surat.versi) ($(ambil d.surat.jenis)), $(ambil d.surat.nominal) rupiah"
  sama "nominal surat" "$(ambil d.surat.nominal)" "$2"
  sama "versi surat" "$(ambil d.surat.versi)" "$3"
  sama "jenis surat" "$(ambil d.surat.jenis)" "$4"
  minta POST "/api/kasus/$1/setujui" "$badan"
  jalankan "$(ambil d.jalan_id)"
  pastikan "$1" terkirim
}

maju() {
  minta POST /api/simulasi/maju "{\"hari_kerja\":$1}"
  echo "  hari toko $(ambil d.hari_ini)"
  sama "hari toko" "$(ambil d.hari_ini)" "$2"
}

echo "1. buka toko contoh"
COOKIE=$(curl -sS -m 30 -o /dev/null -D - "$BASIS/api/ruang" |
  sed -n 's/^[Ss]et-[Cc]ookie: \(ruang=[^;]*\).*/\1/p')
[ -n "$COOKIE" ] || gagal "tidak dapat ruang dari $BASIS"
minta POST /api/ruang/contoh

echo "2. periksa"
mulai=$SECONDS
minta POST /api/jalan
jalan=$(ambil d.id)
jalankan "$jalan"
lama=$((SECONDS - mulai))
langkah=$(ambil d.langkah.length)
echo "  $langkah langkah, $PANGGILAN panggilan lanjut, $lama detik"
minta GET /api/ruang
ai=$(ambil d.mode_ai)
echo "  mode AI: $ai, bisa ditagih $(ambil d.angka.bisa_ditagih)"
[ "$WAJIB_AI" != 1 ] || sama mode_ai "$ai" true
[ "$ai" = true ] && harap=6088000 || harap=6059500
sama bisa_ditagih "$(ambil d.angka.bisa_ditagih)" "$harap"
satu=$(id_kasus SIM-1001)
dua=$(id_kasus SIM-1003)

echo "3. setujui SIM-1001 dan SIM-1003"
setujui "$satu" 1953000 1 pertama
setujui "$dua" 41250 1 pertama

echo "4. platform diam"
maju 14 2027-01-19
pastikan "$satu" terkirim
maju 1 2027-01-20
pastikan "$satu" tanpa_jawaban
pastikan "$dua" tanpa_jawaban

echo "5. berkas sengketa SIM-1003"
minta GET "/api/kasus/$dua/berkas-sengketa"
for bagian in "Urutan kejadian" "Surat yang dikirim" "Daftar bukti" "Pasal 10" "Pasal 11" "Pasal 14"; do
  grep -qF "$bagian" <<<"$ISI" || gagal "berkas sengketa tanpa '$bagian'"
done
echo "  $(wc -l <<<"$ISI") baris"

echo "6. surat lanjutan SIM-1001"
setujui "$satu" 1953000 2 lanjutan

echo "7. platform setuju"
minta POST /api/simulasi/balas "{\"kasus_id\":\"$satu\",\"jenis\":\"setuju\"}"
if [ "$(ambil d.status)" = terkirim ]; then
  # Tanpa AI (atau AI ragu) penjual yang menyatakan artinya.
  [ "$WAJIB_AI" != 1 ] || gagal "balasan harus diartikan manual"
  minta GET "/api/kasus/$satu"
  [ "$(ambil d.pertanyaan?.cara)" = pilih_arti_balasan ] || gagal "balasan tidak ditanyakan"
  keputusan=$(ambil d.pertanyaan.keputusan_id)
  echo "  arti balasan dipilih penjual"
  minta POST "/api/keputusan/$keputusan/koreksi" '{"jenis":"keberatan_disetujui"}'
fi
pastikan "$satu" dijanjikan

echo "8. uang cair"
minta POST /api/simulasi/cairkan "{\"kasus_id\":\"$satu\"}"
pastikan "$satu" kembali

minta DELETE /api/ruang
echo "LULUS ($PANGGILAN panggilan lanjut)"
