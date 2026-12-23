//! 模型係數。數值與說明在 `data/params.toml`，由 pipeline 轉成位元組。

use crate::{Fx, LoadError, bytes::Reader, hash::Hasher};

macro_rules! params {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct Params { $(pub $name: Fx),* }

        impl Params {
            /// 缺少、重複或不認識的係數都視為錯誤，避免設定檔與模型版本不符。
            pub fn from_bytes(data: &[u8]) -> Result<Params, LoadError> {
                let mut r = Reader(data);
                if r.take(8)? != b"H10KPAR\x01" {
                    return Err(LoadError("不是支援的參數檔"));
                }
                $(let mut $name = None;)*
                for _ in 0..r.u32()? {
                    let len = r.u8()?;
                    let name = r.take(usize::from(len))?;
                    let value = Fx::from_raw(r.i64()?);
                    let slot = match name {
                        $(n if n == stringify!($name).as_bytes() => &mut $name,)*
                        _ => return Err(LoadError("參數檔有不認識的係數")),
                    };
                    if slot.replace(value).is_some() {
                        return Err(LoadError("參數檔有重複的係數"));
                    }
                }
                r.finish()?;
                Ok(Params {
                    $($name: $name.ok_or(LoadError(
                        concat!("參數檔缺少係數 ", stringify!($name))
                    ))?),*
                })
            }

            /// 限制在 0 到 1000，讓任何輸入都不會溢位。合理範圍由 pipeline 檢查。
            pub fn clamped(&self) -> Params {
                Params { $($name: self.$name.clamp(Fx::ZERO, Fx::from_int(1000))),* }
            }

            /// 依宣告順序由函式產生每個係數，供測試使用。
            pub fn from_fn(mut f: impl FnMut(&'static str) -> Fx) -> Params {
                Params { $($name: f(stringify!($name))),* }
            }

            /// 與檔案內排列順序無關的雜湊，用來標記實驗使用的參數。
            pub fn hash(&self) -> u64 {
                let mut h = Hasher::default();
                $(h.int(self.$name.raw());)*
                h.finish()
            }
        }
    };
}

params! {
    harvest_persistence,
    harvest_zone_shock,
    harvest_local_shock,
    growth_rate,
    succession_base,
    succession_per_year,
    succession_shock,
    legitimacy_rate,
    travel_burden,
    cultural_distance,
    conquest_penalty,
    conquest_memory,
    loyalty_rate,
    tax_rate,
    upkeep_rate,
    court_rate,
    crisis_shock,
    mobilization,
    campaign_cost,
    aggression,
    caution,
    supply_burden,
    local_resistance,
    defense_hills,
    defense_mountain,
    defense_desert,
    casualty_rate,
    devastation,
    failed_attack_shock,
    lost_land_shock,
    capital_shock,
    cohesion_gain,
    cohesion_decay,
    rebellion_food,
    rebellion_tax,
    rebellion_control,
    rebellion_identity,
    rebellion_legitimacy,
    rebellion_garrison,
    rebellion_threshold,
    rebellion_rate,
    rebellion_join,
    founding_cohesion,
    founding_variation,
}
