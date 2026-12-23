//! 每年變動的狀態。欄位意義見 SPEC.md 第 4 節，設計見 docs/DECISIONS.md 的 D04。

use alloc::vec::Vec;

use crate::{Fx, LoadError, hash::Hasher};

/// 「沒有勢力」：無主之地，或沒有前身。
pub const NO_POLITY: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    Active,
    /// 失去全部領土但仍存在。
    Exiled,
    Extinct,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Government {
    CityState,
    Kingdom,
    Empire,
    TribalLeague,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Subsistence {
    Farming,
    Nomadic,
    Mixed,
}

/// 每個欄位的第 i 項屬於 `World::sites[i]`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Regions {
    pub population: Vec<i64>,
    pub agriculture: Vec<Fx>,
    /// 當年收成倍率，1 為常年。
    pub harvest: Vec<Fx>,
    /// 地方認同群體的編號。
    pub identity: Vec<u16>,
    /// 對現任統治者的認同。
    pub loyalty: Vec<Fx>,
    /// `Polities` 的陣列位置，或 `NO_POLITY`。
    pub controller: Vec<u32>,
}

/// 只增不減：滅亡的勢力保留原位，只改變 `status`。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Polities {
    /// 抽亂數用的穩定編號，見 docs/DECISIONS.md 的 D03。
    pub key: Vec<u32>,
    pub status: Vec<Status>,
    pub capital: Vec<u32>,
    pub government: Vec<Government>,
    pub subsistence: Vec<Subsistence>,
    pub cohesion: Vec<Fx>,
    pub legitimacy: Vec<Fx>,
    pub admin_capacity: Vec<Fx>,
    pub military_org: Vec<Fx>,
    pub ruler_skill: Vec<Fx>,
    pub treasury: Vec<i64>,
    pub reign_years: Vec<u32>,
    /// 前身的 `key`，或 `NO_POLITY`。
    pub parent: Vec<u32>,
    pub founded_tick: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// 已經模擬完的年數。
    pub tick: u32,
    pub regions: Regions,
    pub polities: Polities,
}

impl State {
    pub fn total_population(&self) -> i64 {
        self.regions.population.iter().sum()
    }

    pub fn hash(&self) -> u64 {
        // 完整解構：新增欄位卻忘了納入雜湊時，編譯會失敗。
        let State {
            tick,
            regions,
            polities,
        } = self;
        let Regions {
            population,
            agriculture,
            harvest,
            identity,
            loyalty,
            controller,
        } = regions;
        let Polities {
            key,
            status,
            capital,
            government,
            subsistence,
            cohesion,
            legitimacy,
            admin_capacity,
            military_org,
            ruler_skill,
            treasury,
            reign_years,
            parent,
            founded_tick,
        } = polities;

        let mut h = Hasher::default();
        h.word(u64::from(*tick));
        h.word(population.len() as u64);
        for i in 0..population.len() {
            h.int(population[i]);
            h.int(agriculture[i].raw());
            h.int(harvest[i].raw());
            h.int(loyalty[i].raw());
            h.word(u64::from(identity[i]) << 32 | u64::from(controller[i]));
        }
        h.word(key.len() as u64);
        for i in 0..key.len() {
            h.word(u64::from(key[i]) << 32 | u64::from(capital[i]));
            h.word(
                u64::from(status[i] as u8)
                    | u64::from(government[i] as u8) << 8
                    | u64::from(subsistence[i] as u8) << 16,
            );
            for v in [
                cohesion[i],
                legitimacy[i],
                admin_capacity[i],
                military_org[i],
                ruler_skill[i],
            ] {
                h.int(v.raw());
            }
            h.int(treasury[i]);
            h.word(u64::from(parent[i]) << 32 | u64::from(founded_tick[i]));
            h.word(u64::from(reign_years[i]));
        }
        h.finish()
    }

    /// 任何時候都必須成立的條件。
    pub fn check(&self) -> Result<(), LoadError> {
        let p = &self.polities;
        let r = &self.regions;
        if r.population.iter().any(|v| *v < 0) {
            return Err(LoadError("人口為負"));
        }
        let mut land = alloc::vec![false; p.key.len()];
        for &c in r.controller.iter().filter(|c| **c != NO_POLITY) {
            match land.get_mut(c as usize) {
                Some(has_land) => *has_land = true,
                None => return Err(LoadError("地區的控制者不存在")),
            }
        }
        for (i, has_land) in land.into_iter().enumerate() {
            if has_land != (p.status[i] == Status::Active) {
                return Err(LoadError("勢力狀態與領土不符"));
            }
            if has_land && r.controller.get(p.capital[i] as usize) != Some(&(i as u32)) {
                return Err(LoadError("勢力沒有控制自己的首都"));
            }
        }
        Ok(())
    }
}
