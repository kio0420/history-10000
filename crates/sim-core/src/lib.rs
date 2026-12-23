//! 純模擬核心：位元組進、狀態出。
//!
//! `no_std` 且沒有相依套件，所以檔案、網路、時鐘與 `HashMap` 都無法使用。
#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

extern crate alloc;

mod bytes;
pub mod calendar;
pub mod fx;
pub mod hash;
pub mod params;
mod rebellion;
pub mod record;
pub mod rng;
pub mod rule;
pub mod state;
pub mod step;
mod war;
pub mod world;

pub use fx::Fx;
pub use params::Params;
pub use state::State;
pub use step::Sim;
pub use world::World;

/// 任何會改變模擬結果的修改都必須提升此版本。
pub const MODEL_VERSION: &str = "0.2.0";

/// 輸入資料有問題時的說明。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadError(pub &'static str);

impl core::fmt::Display for LoadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.0)
    }
}

impl core::error::Error for LoadError {}
