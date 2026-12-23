//! 計數器式亂數 Philox4x32-10，見 docs/DECISIONS.md 的 D02。

use crate::fx::{FRAC_BITS, Fx};

/// 編號發布後不可重用或改號，否則舊種子會得到不同的世界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Subsystem {
    ZoneHarvest = 1,
    RegionHarvest = 2,
    Succession = 3,
    /// 進攻方的 key：0 是否考慮出兵、1 目標、2 戰果。
    War = 4,
    /// 地區 id：數個勢力同時攻下一地時由誰取得。
    Contest = 5,
    /// 地區 id：0 發難、1 響應。
    Rebellion = 6,
    /// 新勢力的 key：各項起始條件。
    Founding = 7,
}

fn philox4x32(mut c: [u32; 4], mut k: [u32; 2]) -> [u32; 4] {
    for _ in 0..10 {
        let p0 = 0xD251_1F53_u64 * u64::from(c[0]);
        let p1 = 0xCD9E_8D57_u64 * u64::from(c[2]);
        c = [
            (p1 >> 32) as u32 ^ c[1] ^ k[0],
            p1 as u32,
            (p0 >> 32) as u32 ^ c[3] ^ k[1],
            p0 as u32,
        ];
        k[0] = k[0].wrapping_add(0x9E37_79B9);
        k[1] = k[1].wrapping_add(0xBB67_AE85);
    }
    c
}

/// `random = hash(world_seed, tick, subsystem, entity_id, draw_index)`
pub fn draw(seed: u64, tick: u32, subsystem: Subsystem, entity: u32, index: u32) -> u64 {
    let out = philox4x32(
        [tick, subsystem as u32, entity, index],
        [seed as u32, (seed >> 32) as u32],
    );
    u64::from(out[1]) << 32 | u64::from(out[0])
}

/// 均勻分布於 `[0, 1)`。
pub fn unit(bits: u64) -> Fx {
    Fx::from_raw((bits >> (64 - FRAC_BITS)) as i64)
}

/// 三角分布於 `(-1, 1)`，峰值在 0。使用同一次抽取中互不重疊的位元。
pub fn triangular(bits: u64) -> Fx {
    unit(bits) - unit(bits << 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random123 公布的測試向量。
    #[test]
    fn matches_published_vectors() {
        assert_eq!(
            philox4x32([0; 4], [0; 2]),
            [0x6627_e8d5, 0xe169_c58d, 0xbc57_ac4c, 0x9b00_dbd8]
        );
        assert_eq!(
            philox4x32([u32::MAX; 4], [u32::MAX; 2]),
            [0x408f_276d, 0x41c8_3b0e, 0xa20b_c7c6, 0x6d54_51fd]
        );
        assert_eq!(
            philox4x32(
                [0x243f_6a88, 0x85a3_08d3, 0x1319_8a2e, 0x0370_7344],
                [0xa409_3822, 0x299f_31d0]
            ),
            [0xd16c_fe09, 0x94fd_cceb, 0x5001_e420, 0x2412_6ea1]
        );
    }

    #[test]
    fn every_input_field_matters() {
        let base = draw(1, 2, Subsystem::Succession, 3, 4);
        assert_ne!(base, draw(1 << 32 | 1, 2, Subsystem::Succession, 3, 4));
        assert_ne!(base, draw(1, 3, Subsystem::Succession, 3, 4));
        assert_ne!(base, draw(1, 2, Subsystem::RegionHarvest, 3, 4));
        assert_ne!(base, draw(1, 2, Subsystem::Succession, 4, 4));
        assert_ne!(base, draw(1, 2, Subsystem::Succession, 3, 5));
    }

    #[test]
    fn distributions_are_centered_and_bounded() {
        let n = 100_000;
        let (mut units, mut tris) = (0, 0);
        for i in 0..n {
            let bits = draw(9, 0, Subsystem::ZoneHarvest, i, 0);
            let (u, t) = (unit(bits), triangular(bits));
            assert!(u >= Fx::ZERO && u < Fx::ONE);
            assert!(t > Fx::from_int(-1) && t < Fx::ONE);
            units += u.raw();
            tris += t.raw();
        }
        let one = Fx::ONE.raw();
        let n = i64::from(n);
        assert!((units / n - one / 2).abs() < one / 200);
        assert!((tris / n).abs() < one / 200);
    }
}
