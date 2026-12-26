use crate::{
    agen::baca::Entri,
    aturan::{
        Angka, DataPesanan, Jawaban, JenisKeputusan, Keputusan, Selisih, Sumber, di_jendela_pph,
    },
    galat::Galat,
    uang::Rupiah,
};
use chrono::{Datelike, NaiveDate};
use serde_json::Value;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Isi {
    pub status: String,
    pub nominal: Option<i64>,
    pub jalur: Option<String>,
    pub butuh: Option<String>,
    pub alasan: Option<String>,
    pub tenggat: Option<NaiveDate>,
    pub janji_sampai: Option<NaiveDate>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct Kasus {
    pub id: Uuid,
    pub pesanan_id: Option<Uuid>,
    pub jenis: String,
    pub jawaban: String,
    #[sqlx(flatten)]
    pub isi: Isi,
}

const NAMA_ARTI: [(JenisKeputusan, &str); 9] = [
    (JenisKeputusan::BandingDisetujui, "banding_disetujui"),
    (JenisKeputusan::BandingDitolak, "banding_ditolak"),
    (JenisKeputusan::KlaimDisetujui, "klaim_disetujui"),
    (JenisKeputusan::KlaimDitolak, "klaim_ditolak"),
    (JenisKeputusan::KeberatanDisetujui, "keberatan_disetujui"),
    (JenisKeputusan::KeberatanDitolak, "keberatan_ditolak"),
    (JenisKeputusan::MintaBukti, "minta_bukti"),
    (JenisKeputusan::BukanKeputusan, "bukan_keputusan"),
    (JenisKeputusan::TidakJelas, "tidak_jelas"),
];

pub fn arti_dari(nama: &str) -> Option<JenisKeputusan> {
    NAMA_ARTI.iter().find(|a| a.1 == nama).map(|a| a.0)
}

pub fn nama_arti(jenis: JenisKeputusan) -> Option<&'static str> {
    NAMA_ARTI.iter().find(|a| a.0 == jenis).map(|a| a.1)
}

pub async fn semua(tx: &mut PgConnection, ruang_id: Uuid) -> Result<Vec<Kasus>, Galat> {
    Ok(sqlx::query_as(
        "SELECT id, pesanan_id, jenis, jawaban::text AS jawaban, status, nominal, jalur, butuh,
                alasan, tenggat, janji_sampai
         FROM kasus WHERE ruang_id = $1 ORDER BY dibuat, id",
    )
    .bind(ruang_id)
    .fetch_all(tx)
    .await?)
}

/// Kasus ruang lain sama saja dengan tidak ada.
pub async fn satu(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<Kasus, Galat> {
    sqlx::query_as(
        "SELECT id, pesanan_id, jenis, jawaban::text AS jawaban, status, nominal, jalur, butuh,
                alasan, tenggat, janji_sampai
         FROM kasus WHERE ruang_id = $1 AND id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(tx)
    .await?
    .ok_or(Galat::TidakAda)
}

pub async fn ada(tx: &mut PgConnection, ruang_id: Uuid) -> Result<bool, Galat> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM kasus WHERE ruang_id = $1)")
            .bind(ruang_id)
            .fetch_one(tx)
            .await?,
    )
}

/// Data semua pesanan (atau satu) dan data tingkat toko untuk `pph_agustus`, tanpa kueri
/// per pesanan.
pub async fn muat(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    hanya: Option<Uuid>,
    kasus: &[Kasus],
) -> Result<(BTreeMap<Uuid, DataPesanan>, DataPesanan), Galat> {
    let cakupan: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT dari, sampai FROM laporan
         WHERE ruang_id = $1 AND jenis = 'penghasilan' AND dari IS NOT NULL AND sampai IS NOT NULL",
    )
    .bind(ruang_id)
    .fetch_all(&mut *tx)
    .await?;
    let kosong = DataPesanan {
        nomor: None,
        status: None,
        dibuat: None,
        total_cocok: true,
        komponen: vec![],
        penyesuaian: vec![],
        selisih: None,
        keputusan: vec![],
        ada_foto_timbangan: false,
        sudah_dikirim: false,
        jawaban: Jawaban::default(),
        cakupan,
    };
    let mut toko = kosong.clone();

    type BarisPesanan = (Uuid, String, Option<String>, Option<NaiveDate>, bool);
    let baris: Vec<BarisPesanan> = sqlx::query_as(
        "SELECT id, nomor, status, dibuat_pada, total_cocok FROM pesanan
         WHERE ruang_id = $1 AND ($2::uuid IS NULL OR id = $2)",
    )
    .bind(ruang_id)
    .bind(hanya)
    .fetch_all(&mut *tx)
    .await?;
    let mut nomor_ke_id = HashMap::new();
    let mut hasil = BTreeMap::new();
    for (id, nomor, status, dibuat, total_cocok) in baris {
        nomor_ke_id.insert(nomor.clone(), id);
        let data = DataPesanan {
            nomor: Some(nomor),
            status,
            dibuat,
            total_cocok,
            ..kosong.clone()
        };
        hasil.insert(id, data);
    }

    type BarisKomponen = (i64, Uuid, String, i64, Option<NaiveDate>);
    let komponen: Vec<BarisKomponen> = sqlx::query_as(
        "SELECT id, pesanan_id, nama, jumlah, dilepas_pada FROM komponen
         WHERE ruang_id = $1 AND ($2::uuid IS NULL OR pesanan_id = $2) ORDER BY id",
    )
    .bind(ruang_id)
    .bind(hanya)
    .fetch_all(&mut *tx)
    .await?;
    for (id, pesanan_id, nama, jumlah, tanggal) in komponen {
        let Some(d) = hasil.get_mut(&pesanan_id) else {
            continue;
        };
        let angka = Angka {
            sumber: Sumber::Komponen(id),
            nama,
            alasan: String::new(),
            jumlah: Rupiah(jumlah),
            tanggal,
        };
        if angka.nama.eq_ignore_ascii_case("PPh 22") {
            // Nilai positif mengurangi tagihan (R29), jadi ikut harus cocok.
            let kembali = angka.jumlah.0 > 0
                && angka
                    .tanggal
                    .is_none_or(|t| (t.month() == 8 || t.month() == 9) && t.year() == 2026);
            toko.total_cocok &= d.total_cocok || !(di_jendela_pph(angka.tanggal) || kembali);
            toko.komponen.push(angka.clone());
        }
        d.komponen.push(angka);
    }

    type BarisSesuai = (i64, Option<String>, Option<NaiveDate>, String, String, i64);
    let penyesuaian: Vec<BarisSesuai> = sqlx::query_as(
        "SELECT id, nomor_pesanan, tanggal, tipe, alasan, jumlah FROM penyesuaian
         WHERE ruang_id = $1 ORDER BY id",
    )
    .bind(ruang_id)
    .fetch_all(&mut *tx)
    .await?;
    for (id, nomor, tanggal, tipe, alasan, jumlah) in penyesuaian {
        let angka = Angka {
            sumber: Sumber::Penyesuaian(id),
            nama: tipe,
            alasan,
            jumlah: Rupiah(jumlah),
            tanggal,
        };
        let pemilik = nomor.and_then(|n| nomor_ke_id.get(&n));
        if let Some(d) = pemilik.and_then(|id| hasil.get_mut(id)) {
            d.penyesuaian.push(angka.clone());
        }
        toko.penyesuaian.push(angka);
    }

    let selisih: Vec<(i64, Uuid, i64, i64)> = sqlx::query_as(
        "SELECT id, pesanan_id, estimasi, aktual FROM selisih_ongkir
         WHERE ruang_id = $1 AND ($2::uuid IS NULL OR pesanan_id = $2)",
    )
    .bind(ruang_id)
    .bind(hanya)
    .fetch_all(&mut *tx)
    .await?;
    for (id, pesanan_id, estimasi, aktual) in selisih {
        if let Some(d) = hasil.get_mut(&pesanan_id) {
            d.selisih = Some(Selisih {
                sumber: Sumber::Selisih(id),
                estimasi: Rupiah(estimasi),
                aktual: Rupiah(aktual),
            });
        }
    }

    type BarisKeputusan = (
        Uuid,
        String,
        String,
        NaiveDate,
        Option<i64>,
        Option<NaiveDate>,
    );
    let keputusan: Vec<BarisKeputusan> = sqlx::query_as(
        "SELECT id, nomor_pesanan, jenis, tanggal, nominal, janji_sampai FROM keputusan
         WHERE ruang_id = $1 AND aktif ORDER BY tanggal, dibuat, id",
    )
    .bind(ruang_id)
    .fetch_all(&mut *tx)
    .await?;
    for (id, nomor, jenis, tanggal, nominal, janji_sampai) in keputusan {
        let Some(d) = nomor_ke_id.get(&nomor).and_then(|id| hasil.get_mut(id)) else {
            continue;
        };
        let jenis = arti_dari(&jenis).unwrap_or(JenisKeputusan::TidakJelas);
        d.keputusan.push(Keputusan {
            sumber: Sumber::Keputusan(id),
            jenis,
            tanggal,
            nominal: nominal.map(Rupiah),
            janji_sampai,
        });
    }

    let foto: Vec<Uuid> = sqlx::query_scalar(
        "SELECT k.pesanan_id FROM bukti b
         JOIN berkas f ON f.ruang_id = $1 AND f.id = b.berkas_id AND f.jenis = 'foto_timbangan'
         JOIN kasus k ON k.ruang_id = $1 AND k.id = b.kasus_id
         WHERE b.ruang_id = $1 AND k.pesanan_id IS NOT NULL",
    )
    .bind(ruang_id)
    .fetch_all(&mut *tx)
    .await?;
    for id in foto {
        if let Some(d) = hasil.get_mut(&id) {
            d.ada_foto_timbangan = true;
        }
    }

    let dikirim: Vec<Uuid> = sqlx::query_scalar(
        "SELECT c.pesanan_id FROM kiriman k
         JOIN surat s ON s.ruang_id = $1 AND s.id = k.surat_id
         JOIN kasus c ON c.ruang_id = $1 AND c.id = s.kasus_id
         WHERE k.ruang_id = $1 AND c.jenis = 'selisih_ongkir' AND c.pesanan_id IS NOT NULL",
    )
    .bind(ruang_id)
    .fetch_all(tx)
    .await?;
    for id in dikirim {
        if let Some(d) = hasil.get_mut(&id) {
            d.sudah_dikirim = true;
        }
    }

    // Jawaban menempel pada kasus, tetapi membenarkan angka berlaku untuk pesanannya.
    for k in kasus {
        let Ok(j) = serde_json::from_str::<Value>(&k.jawaban) else {
            continue;
        };
        let d = match k.pesanan_id {
            Some(id) => hasil.get_mut(&id),
            None => Some(&mut toko),
        };
        if let Some(d) = d {
            d.jawaban.tetap_ajukan |= j["tetap_ajukan"] == true;
            d.jawaban.angka_benar |= j["angka_benar"] == true;
            d.jawaban.belum_masuk |= j["belum_masuk"] == true;
        }
    }
    Ok((hasil, toko))
}

pub async fn data_pesanan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    pesanan_id: Uuid,
) -> Result<DataPesanan, Galat> {
    let kasus = semua(tx, ruang_id).await?;
    let (mut data, _) = muat(tx, ruang_id, Some(pesanan_id), &kasus).await?;
    data.remove(&pesanan_id).ok_or(Galat::TidakAda)
}

/// Kiriman terakhir suatu kasus. `sesudah`: keputusan pesanannya yang tercatat sesudah kiriman
/// itu dibuat; hanya itu yang bisa menjawabnya (R45).
pub struct Terkirim {
    pub tanggal: NaiveDate,
    pub batas: NaiveDate,
    pub sesudah: Vec<Uuid>,
}

pub async fn kiriman(
    tx: &mut PgConnection,
    ruang_id: Uuid,
) -> Result<HashMap<Uuid, Terkirim>, Galat> {
    let baris: Vec<(Uuid, NaiveDate, NaiveDate, Vec<Uuid>)> = sqlx::query_as(
        "SELECT s.kasus_id, k.tanggal, k.batas_tanggapan, ARRAY(
           SELECT h.id FROM kasus c
           JOIN pesanan p ON p.ruang_id = $1 AND p.id = c.pesanan_id
           JOIN keputusan h ON h.ruang_id = $1 AND h.nomor_pesanan = p.nomor
           JOIN dokumen d ON d.ruang_id = $1 AND d.id = h.dokumen_id
           -- Waktu dokumennya, supaya koreksi atas balasan lama tidak menjawab kiriman baru.
           WHERE c.ruang_id = $1 AND c.id = s.kasus_id AND d.dibuat > k.dibuat)
         FROM kiriman k
         JOIN surat s ON s.ruang_id = $1 AND s.id = k.surat_id
         WHERE k.ruang_id = $1 ORDER BY s.versi",
    )
    .bind(ruang_id)
    .fetch_all(tx)
    .await?;
    Ok(baris
        .into_iter()
        .map(|(kasus, tanggal, batas, sesudah)| {
            let t = Terkirim {
                tanggal,
                batas,
                sesudah,
            };
            (kasus, t)
        })
        .collect())
}

pub(crate) async fn ubah(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    isi: &Isi,
) -> Result<(), Galat> {
    sqlx::query(
        "UPDATE kasus SET status = $3, nominal = $4, jalur = $5, butuh = $6, alasan = $7,
           tenggat = $8, janji_sampai = $9, diubah = now(),
           -- Pertanyaan agen hanya berlaku untuk keadaan saat ditanyakan.
           catatan = CASE WHEN status = $3 THEN catatan ELSE '' END
         WHERE ruang_id = $1 AND id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .bind(&isi.status)
    .bind(isi.nominal)
    .bind(&isi.jalur)
    .bind(&isi.butuh)
    .bind(&isi.alasan)
    .bind(isi.tenggat)
    .bind(isi.janji_sampai)
    .execute(tx)
    .await?;
    Ok(())
}

pub(crate) async fn catat(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus: &[Uuid],
    dari: Option<&str>,
    ke: &[&str],
    pelaku: &str,
    sebab: &str,
) -> Result<(), Galat> {
    sqlx::query(
        "INSERT INTO peristiwa (ruang_id, kasus_id, dari, ke, pelaku, sebab)
         SELECT $1, x.kasus, $4, x.ke, $5, $6 FROM UNNEST($2::uuid[], $3::text[]) AS x(kasus, ke)",
    )
    .bind(ruang_id)
    .bind(kasus)
    .bind(ke)
    .bind(dari)
    .bind(pelaku)
    .bind(sebab)
    .execute(tx)
    .await?;
    Ok(())
}

pub type KasusBaru = (Option<Uuid>, &'static str, Isi, Vec<Sumber>);

pub async fn buat(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    baru: &[KasusBaru],
) -> Result<HashMap<(Option<Uuid>, String), Uuid>, Galat> {
    let baris: Vec<(Uuid, Option<Uuid>, String)> = sqlx::query_as(
        "INSERT INTO kasus (ruang_id, pesanan_id, jenis, status, nominal, jalur, butuh, alasan,
           tenggat, janji_sampai)
         SELECT $1, * FROM UNNEST($2::uuid[], $3::text[], $4::text[], $5::bigint[], $6::text[],
           $7::text[], $8::text[], $9::date[], $10::date[])
         RETURNING id, pesanan_id, jenis",
    )
    .bind(ruang_id)
    .bind(baru.iter().map(|b| b.0).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.1).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.2.status.as_str()).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.2.nominal).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.2.jalur.clone()).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.2.butuh.clone()).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.2.alasan.clone()).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.2.tenggat).collect::<Vec<_>>())
    .bind(baru.iter().map(|b| b.2.janji_sampai).collect::<Vec<_>>())
    .fetch_all(tx)
    .await?;
    Ok(baris.into_iter().map(|b| ((b.1, b.2), b.0)).collect())
}

/// Kolom tabel `bukti`: kasus, komponen, penyesuaian, selisih, keputusan.
pub type BarisBukti = (Uuid, Option<i64>, Option<i64>, Option<i64>, Option<Uuid>);

pub fn baris_bukti(kasus: Uuid, sumber: Sumber) -> BarisBukti {
    match sumber {
        Sumber::Komponen(i) => (kasus, Some(i), None, None, None),
        Sumber::Penyesuaian(i) => (kasus, None, Some(i), None, None),
        Sumber::Selisih(i) => (kasus, None, None, Some(i), None),
        Sumber::Keputusan(i) => (kasus, None, None, None, Some(i)),
    }
}

/// Menyamakan bukti baris laporan dan pesan untuk `kasus`. Foto dan aturan tidak disentuh.
pub async fn samakan_bukti(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus: &[Uuid],
    mut harus: HashSet<BarisBukti>,
) -> Result<(), Galat> {
    type Lama = (
        i64,
        Uuid,
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Option<Uuid>,
    );
    let lama: Vec<Lama> = sqlx::query_as(
        "SELECT id, kasus_id, komponen_id, penyesuaian_id, selisih_id, keputusan_id FROM bukti
         WHERE ruang_id = $1 AND kasus_id = ANY($2) AND berkas_id IS NULL AND aturan IS NULL",
    )
    .bind(ruang_id)
    .bind(kasus)
    .fetch_all(&mut *tx)
    .await?;
    let basi: Vec<i64> = lama
        .into_iter()
        .filter(|b| !harus.remove(&(b.1, b.2, b.3, b.4, b.5)))
        .map(|b| b.0)
        .collect();
    if !basi.is_empty() {
        sqlx::query("DELETE FROM bukti WHERE ruang_id = $1 AND id = ANY($2)")
            .bind(ruang_id)
            .bind(basi)
            .execute(&mut *tx)
            .await?;
    }
    if harus.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO bukti
           (ruang_id, kasus_id, komponen_id, penyesuaian_id, selisih_id, keputusan_id)
         SELECT $1, * FROM UNNEST($2::uuid[], $3::bigint[], $4::bigint[], $5::bigint[], $6::uuid[])",
    )
    .bind(ruang_id)
    .bind(harus.iter().map(|b| b.0).collect::<Vec<_>>())
    .bind(harus.iter().map(|b| b.1).collect::<Vec<_>>())
    .bind(harus.iter().map(|b| b.2).collect::<Vec<_>>())
    .bind(harus.iter().map(|b| b.3).collect::<Vec<_>>())
    .bind(harus.iter().map(|b| b.4).collect::<Vec<_>>())
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn nomor_ruang(tx: &mut PgConnection, ruang_id: Uuid) -> Result<HashSet<String>, Galat> {
    let nomor: Vec<String> = sqlx::query_scalar("SELECT nomor FROM pesanan WHERE ruang_id = $1")
        .bind(ruang_id)
        .fetch_all(tx)
        .await?;
    Ok(nomor.into_iter().collect())
}

pub async fn pesan_belum_dibaca(
    tx: &mut PgConnection,
    ruang_id: Uuid,
) -> Result<Vec<(Uuid, String, NaiveDate)>, Galat> {
    Ok(sqlx::query_as(
        "SELECT id, teks, tanggal FROM dokumen
         WHERE ruang_id = $1 AND dibaca_pada IS NULL AND dibenarkan ORDER BY tanggal, dibuat, id",
    )
    .bind(ruang_id)
    .fetch_all(tx)
    .await?)
}

/// Pesan yang datang sebelum laporannya dibaca ulang begitu nomornya dikenal (nomor angka semua
/// hanya terbaca lewat daftar pesanan). Koreksi penjual tidak disentuh.
pub async fn baca_ulang_tanpa_nomor(tx: &mut PgConnection, ruang_id: Uuid) -> Result<(), Galat> {
    sqlx::query(
        "WITH q AS (
           UPDATE keputusan k SET aktif = false
           WHERE k.ruang_id = $1 AND k.aktif AND k.nomor_pesanan = '?' AND k.dibaca_oleh <> 'penjual'
             AND NOT EXISTS (SELECT 1 FROM keputusan s WHERE s.ruang_id = $1
               AND s.dokumen_id = k.dokumen_id AND s.dibaca_oleh = 'penjual')
             AND EXISTS (SELECT 1 FROM dokumen d
               JOIN pesanan p ON p.ruang_id = $1 AND strpos(d.teks, p.nomor) > 0
               WHERE d.ruang_id = $1 AND d.id = k.dokumen_id)
           RETURNING k.dokumen_id)
         UPDATE dokumen SET dibaca_pada = NULL
         WHERE ruang_id = $1 AND id IN (SELECT dokumen_id FROM q)",
    )
    .bind(ruang_id)
    .execute(tx)
    .await?;
    Ok(())
}

/// Entri tanpa nomor pesanan disimpan sebagai `?` `tidak_jelas`, untuk ditanyakan ke penjual.
pub async fn simpan_keputusan(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    entri: &[(Uuid, NaiveDate, Entri)],
    dibaca: &[Uuid],
    oleh: &str,
) -> Result<(), Galat> {
    let tanpa = |e: &Entri| e.nomor_pesanan.is_none();
    let arti = |e: &Entri| {
        let jenis = if tanpa(e) {
            JenisKeputusan::TidakJelas
        } else {
            e.jenis
        };
        NAMA_ARTI.iter().find(|a| a.0 == jenis).map(|a| a.1)
    };
    sqlx::query(
        "INSERT INTO keputusan (ruang_id, dokumen_id, nomor_pesanan, jenis, tanggal, nominal,
           janji_sampai, kutipan, dibaca_oleh)
         SELECT $1, *, $9 FROM UNNEST($2::uuid[], $3::text[], $4::text[], $5::date[],
           $6::bigint[], $7::date[], $8::text[])
         ON CONFLICT DO NOTHING",
    )
    .bind(ruang_id)
    .bind(entri.iter().map(|e| e.0).collect::<Vec<_>>())
    .bind(
        entri
            .iter()
            .map(|e| e.2.nomor_pesanan.as_deref().unwrap_or("?"))
            .collect::<Vec<_>>(),
    )
    .bind(entri.iter().map(|e| arti(&e.2)).collect::<Vec<_>>())
    .bind(entri.iter().map(|e| e.1).collect::<Vec<_>>())
    .bind(
        entri
            .iter()
            .map(|e| e.2.nominal.filter(|_| !tanpa(&e.2)).map(|n| n.0))
            .collect::<Vec<_>>(),
    )
    .bind(
        entri
            .iter()
            .map(|e| e.2.janji_sampai.filter(|_| !tanpa(&e.2)))
            .collect::<Vec<_>>(),
    )
    .bind(
        entri
            .iter()
            .map(|e| e.2.kutipan.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(oleh)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE dokumen SET dibaca_pada = now() WHERE ruang_id = $1 AND id = ANY($2)")
        .bind(ruang_id)
        .bind(dibaca)
        .execute(tx)
        .await?;
    Ok(())
}

pub(super) fn json(teks: String) -> Result<Value, Galat> {
    serde_json::from_str(&teks).map_err(|e| {
        eprintln!("json: {e}");
        Galat::Gangguan
    })
}

/// Angka utama, jumlah pesanan, dan daftar kasus: tenggat terdekat dulu, lalu rupiah terbesar.
pub async fn ringkasan(tx: &mut PgConnection, ruang_id: Uuid) -> Result<Value, Galat> {
    let teks: String = sqlx::query_scalar(
        "SELECT json_build_object(
           'jumlah_pesanan', (SELECT count(*) FROM pesanan WHERE ruang_id = $1),
           'angka', (SELECT json_build_object(
               'bisa_ditagih', coalesce(sum(nominal) FILTER (WHERE status = 'siap'), 0),
               'sedang_ditagih', coalesce(sum(nominal) FILTER (WHERE status IN
                 ('disetujui','terkirim','tanpa_jawaban','dijanjikan')), 0),
               'kembali', coalesce(sum(nominal) FILTER (WHERE status = 'kembali'), 0),
               'butuh_jawaban', count(*) FILTER (WHERE status = 'ditahan'))
             FROM kasus WHERE ruang_id = $1),
           'kasus', (SELECT coalesce(json_agg(x ORDER BY x.tenggat NULLS LAST,
               x.nominal DESC NULLS LAST, x.nomor_pesanan, x.jenis), '[]')
             FROM (SELECT k.id, p.nomor AS nomor_pesanan, k.jenis, k.status, k.nominal, k.jalur,
                     k.butuh, k.alasan, k.tenggat, k.janji_sampai
                   FROM kasus k
                   LEFT JOIN pesanan p ON p.ruang_id = $1 AND p.id = k.pesanan_id
                   WHERE k.ruang_id = $1) x))::text",
    )
    .bind(ruang_id)
    .fetch_one(tx)
    .await?;
    json(teks)
}

pub async fn rincian(tx: &mut PgConnection, ruang_id: Uuid, id: Uuid) -> Result<Value, Galat> {
    let teks: Option<String> = sqlx::query_scalar(
        "SELECT json_build_object(
           'id', k.id, 'jenis', k.jenis, 'nomor_pesanan', p.nomor, 'dibuat_pada', p.dibuat_pada,
           'status', k.status, 'nominal', k.nominal, 'jalur', k.jalur, 'butuh', k.butuh,
           'alasan', k.alasan, 'tenggat', k.tenggat, 'janji_sampai', k.janji_sampai,
           'jawaban', k.jawaban,
           'catatan', CASE WHEN k.status = 'ditahan' THEN nullif(k.catatan, '') END,
           'bukti', (SELECT coalesce(json_agg(u.isi ORDER BY u.urut, u.tanggal, u.baris), '[]')
             FROM (
               SELECT 1 AS urut, c.dilepas_pada AS tanggal, c.baris, json_build_object(
                   'jenis', 'laporan', 'laporan', l.nama, 'sheet', c.sheet, 'baris', c.baris,
                   'kolom', c.nama, 'rupiah', c.jumlah, 'tanggal', c.dilepas_pada) AS isi
                 FROM bukti b
                 JOIN komponen c ON c.ruang_id = $1 AND c.id = b.komponen_id
                 JOIN laporan l ON l.ruang_id = $1 AND l.id = c.laporan_id
                 WHERE b.ruang_id = $1 AND b.kasus_id = $2
               UNION ALL
               SELECT 1, a.tanggal, a.baris, json_build_object(
                   'jenis', 'laporan', 'laporan', l.nama, 'sheet', 'Adjustment', 'baris', a.baris,
                   'kolom', a.tipe, 'alasan', a.alasan, 'rupiah', a.jumlah, 'tanggal', a.tanggal)
                 FROM bukti b
                 JOIN penyesuaian a ON a.ruang_id = $1 AND a.id = b.penyesuaian_id
                 JOIN laporan l ON l.ruang_id = $1 AND l.id = a.laporan_id
                 WHERE b.ruang_id = $1 AND b.kasus_id = $2
               UNION ALL
               SELECT 1, NULL, s.baris, json_build_object(
                   'jenis', 'laporan', 'laporan', l.nama, 'sheet', 'Shipping Fee Discrepancy',
                   'baris', s.baris,
                   'kolom', 'Ongkos Kirim yang Dibayarkan dikurangi Estimasi Ongkos Kirim',
                   'rupiah', s.aktual - s.estimasi, 'estimasi', s.estimasi, 'aktual', s.aktual)
                 FROM bukti b
                 JOIN selisih_ongkir s ON s.ruang_id = $1 AND s.id = b.selisih_id
                 JOIN laporan l ON l.ruang_id = $1 AND l.id = s.laporan_id
                 WHERE b.ruang_id = $1 AND b.kasus_id = $2
               UNION ALL
               SELECT 2, h.tanggal, NULL, json_build_object(
                   'jenis', 'pesan', 'keputusan_id', h.id, 'kutipan', h.kutipan,
                   'tanggal', h.tanggal, 'arti', h.jenis, 'rupiah', h.nominal)
                 FROM bukti b
                 JOIN keputusan h ON h.ruang_id = $1 AND h.id = b.keputusan_id
                 WHERE b.ruang_id = $1 AND b.kasus_id = $2
               UNION ALL
               SELECT 3, NULL, NULL, json_build_object(
                   'jenis', 'foto', 'berkas_id', f.id, 'foto', f.jenis)
                 FROM bukti b
                 JOIN berkas f ON f.ruang_id = $1 AND f.id = b.berkas_id
                 WHERE b.ruang_id = $1 AND b.kasus_id = $2
             ) u),
           'riwayat', (SELECT coalesce(json_agg(json_build_object(
               'dari', dari, 'ke', ke, 'pelaku', pelaku, 'sebab', sebab, 'waktu', dibuat)
               ORDER BY id), '[]')
             FROM peristiwa WHERE ruang_id = $1 AND kasus_id = $2))::text
         FROM kasus k
         LEFT JOIN pesanan p ON p.ruang_id = $1 AND p.id = k.pesanan_id
         WHERE k.ruang_id = $1 AND k.id = $2",
    )
    .bind(ruang_id)
    .bind(id)
    .fetch_optional(tx)
    .await?;
    json(teks.ok_or(Galat::TidakAda)?)
}

/// Pesan terbaru dari jenis yang diminta, untuk dikutip di pertanyaan.
pub async fn pesan_terkait(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    nomor: &str,
    jenis: &[&str],
) -> Result<Option<(Uuid, String, NaiveDate)>, Galat> {
    Ok(sqlx::query_as(
        "SELECT id, kutipan, tanggal FROM keputusan
         WHERE ruang_id = $1 AND nomor_pesanan = $2 AND aktif AND jenis = ANY($3)
         ORDER BY tanggal DESC, (jenis = 'tidak_jelas') DESC, dibuat DESC LIMIT 1",
    )
    .bind(ruang_id)
    .bind(nomor)
    .bind(jenis)
    .fetch_optional(tx)
    .await?)
}

pub async fn jawab(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
    jawaban: &str,
) -> Result<(), Galat> {
    sqlx::query("UPDATE kasus SET jawaban = jawaban || $3::jsonb WHERE ruang_id = $1 AND id = $2")
        .bind(ruang_id)
        .bind(id)
        .bind(jawaban)
        .execute(tx)
        .await?;
    Ok(())
}

pub const MAKS_FOTO: i64 = 10;

pub async fn simpan_foto(
    tx: &mut PgConnection,
    ruang_id: Uuid,
    kasus_id: Uuid,
    jenis: &str,
    mime: &str,
    isi: &[u8],
) -> Result<(), Galat> {
    let jumlah: i64 = sqlx::query_scalar("SELECT count(*) FROM berkas WHERE ruang_id = $1")
        .bind(ruang_id)
        .fetch_one(&mut *tx)
        .await?;
    if jumlah >= MAKS_FOTO {
        return Err(Galat::RuangPenuh("Sudah ada 10 foto di ruang ini."));
    }
    sqlx::query(
        "WITH f AS (
           INSERT INTO berkas (ruang_id, jenis, mime, isi) VALUES ($1, $3, $4, $5) RETURNING id)
         INSERT INTO bukti (ruang_id, kasus_id, berkas_id) SELECT $1, $2, id FROM f",
    )
    .bind(ruang_id)
    .bind(kasus_id)
    .bind(jenis)
    .bind(mime)
    .bind(isi)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn foto(
    db: &mut PgConnection,
    ruang_id: Uuid,
    id: Uuid,
) -> Result<(String, Vec<u8>), Galat> {
    sqlx::query_as("SELECT mime, isi FROM berkas WHERE ruang_id = $1 AND id = $2")
        .bind(ruang_id)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(Galat::TidakAda)
}
