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
}
