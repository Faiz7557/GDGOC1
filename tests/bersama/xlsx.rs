// Berkas uji .xlsx dan .zip dibuat di memori.
use rust_xlsxwriter::Workbook;
use std::io::{Cursor, Read, Write};

#[derive(Clone)]
pub enum S {
    T(&'static str),
    A(f64),
    K,
}
pub use S::{A, K, T};

pub fn buku(sheets: &[(&str, Vec<Vec<S>>)]) -> Vec<u8> {
    let mut buku = Workbook::new();
    for (nama, baris) in sheets {
        let lembar = buku.add_worksheet();
        lembar.set_name(*nama).unwrap();
        for (r, isi) in baris.iter().enumerate() {
            for (c, sel) in isi.iter().enumerate() {
                let (r, c) = (r as u32, c as u16);
                match sel {
                    T(t) => {
                        lembar.write_string(r, c, *t).unwrap();
                    }
                    A(a) => {
                        lembar.write_number(r, c, *a).unwrap();
                    }
                    K => {}
                }
            }
        }
    }
    buku.save_to_buffer().unwrap()
}

/// Zip berisi nol sebanyak `mega` MB, ditulis per potongan supaya tidak pernah utuh di memori.
pub fn zip_nol(mega: usize) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "xl/sharedStrings.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    let potongan = vec![0u8; 1 << 20];
    for _ in 0..mega {
        zip.write_all(&potongan).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Ganti ukuran-setelah-dibuka milik `nama` di header lokal dan direktori pusat.
pub fn palsukan_ukuran(mut zip: Vec<u8>, nama: &str, ukuran: u32) -> Vec<u8> {
    // (tanda, letak ukuran, letak nama) menurut format zip.
    for (tanda, letak_ukuran, letak_nama) in [(b"PK\x03\x04", 22, 30), (b"PK\x01\x02", 24, 46)] {
        let awal = (0..zip.len())
            .find(|&i| {
                zip[i..].starts_with(tanda)
                    && zip[i..]
                        .get(letak_nama..)
                        .is_some_and(|x| x.starts_with(nama.as_bytes()))
            })
            .unwrap()
            + letak_ukuran;
        zip[awal..awal + 4].copy_from_slice(&ukuran.to_le_bytes());
    }
    zip
}

/// Ganti isi satu entri zip, untuk bentuk xlsx yang tidak bisa ditulis rust_xlsxwriter.
pub fn ganti_isi(zip: &[u8], nama: &str, ubah: impl Fn(String) -> String) -> Vec<u8> {
    let mut lama = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
    let mut baru = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..lama.len() {
        let mut entri = lama.by_index(i).unwrap();
        let judul = entri.name().unwrap().into_owned();
        let mut isi = Vec::new();
        entri.read_to_end(&mut isi).unwrap();
        if judul == nama {
            isi = ubah(String::from_utf8(isi).unwrap()).into_bytes();
        }
        baru.start_file(judul, zip::write::SimpleFileOptions::default())
            .unwrap();
        baru.write_all(&isi).unwrap();
    }
    baru.finish().unwrap().into_inner()
}
