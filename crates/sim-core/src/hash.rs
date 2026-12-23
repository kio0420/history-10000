//! 狀態雜湊，見 docs/DECISIONS.md 的 D05。

pub struct Hasher(u64);

impl Default for Hasher {
    fn default() -> Self {
        Hasher(0x6A09_E667_F3BC_C908)
    }
}

impl Hasher {
    pub fn word(&mut self, w: u64) {
        let mut z = (self.0 ^ w).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        self.0 = z ^ (z >> 31);
    }

    pub fn int(&mut self, v: i64) {
        self.word(v as u64);
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}
