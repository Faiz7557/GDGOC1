pub mod baca;

/// Siapa yang membaca pesan dan menyelidiki. Tugas 8 mengisi `Luna` dengan kliennya.
#[derive(Debug, Clone, Default)]
pub enum Otak {
    #[default]
    Mati,
    Luna,
}

impl Otak {
    pub fn aktif(&self) -> bool {
        !matches!(self, Otak::Mati)
    }
}
