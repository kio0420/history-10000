//! 每年變動的狀態。欄位意義見 SPEC.md 第 4 節，設計見 docs/DECISIONS.md 的 D04。

use alloc::vec::Vec;

use crate::{Fx, LoadError, hash::Hasher};

/// 「沒有勢力」：無主之地，或沒有前身。
pub const NO_POLITY: u32 = u32::MAX;
pub const UNREACHABLE: u32 = u32::MAX;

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
    /// 沿控制者的領土走到首都的最低成本；到不了或無主時為 `UNREACHABLE`。
    pub distance: Vec<u32>,
    /// 控制力，0 到 1。
    pub control: Vec<Fx>,
    /// 近期被征服造成的控制力損失，逐年消退。
    pub conquest: Vec<Fx>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Polity {
    /// 抽亂數用的穩定編號，見 docs/DECISIONS.md 的 D03。
    pub key: u32,
    pub status: Status,
    /// `World::sites` 的陣列位置。滅亡後保留最後的首都。
    pub capital: u32,
    pub government: Government,
    pub subsistence: Subsistence,
    pub cohesion: Fx,
    pub legitimacy: Fx,
    pub admin_capacity: Fx,
    pub military_org: Fx,
    pub ruler_skill: Fx,
    pub treasury: i64,
    pub reign_years: u32,
    /// 前身的 `key`，或 `NO_POLITY`。
    pub parent: u32,
    pub founded_tick: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// 已經模擬完的年數。
    pub tick: u32,
    pub regions: Regions,
    /// 存活的勢力，依成立先後排列。
    pub polities: Vec<Polity>,
    /// 已滅亡的勢力，依滅亡先後排列。只供追溯前身，不再變動。
    pub fallen: Vec<Polity>,
}

impl State {
    pub fn total_population(&self) -> i64 {
        self.regions.population.iter().sum()
    }

    /// 陣列位置換成 `key`；`NO_POLITY` 維持不變。
    pub fn key_of(&self, index: u32) -> u32 {
        self.polities
            .get(index as usize)
            .map_or(NO_POLITY, |p| p.key)
    }

    pub fn hash(&self) -> u64 {
        // 完整解構：新增欄位卻忘了納入雜湊時，編譯會失敗。
        let State {
            tick,
            regions,
            polities,
            fallen,
        } = self;
        let Regions {
            population,
            agriculture,
            harvest,
            identity,
            loyalty,
            controller,
            distance,
            control,
            conquest,
        } = regions;
        let mut h = Hasher::default();
        h.word(u64::from(*tick));
        h.word(population.len() as u64);
        for i in 0..population.len() {
            h.int(population[i]);
            h.int(agriculture[i].raw());
            h.int(harvest[i].raw());
            h.int(loyalty[i].raw());
            h.word(u64::from(identity[i]) << 32 | u64::from(controller[i]));
            h.word(u64::from(distance[i]));
            h.int(control[i].raw());
            h.int(conquest[i].raw());
        }
        h.word(polities.len() as u64);
        h.word(fallen.len() as u64);
        for polity in polities.iter().chain(fallen) {
            let Polity {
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
            } = polity;
            h.word(u64::from(*key) << 32 | u64::from(*capital));
            h.word(
                u64::from(*status as u8)
                    | u64::from(*government as u8) << 8
                    | u64::from(*subsistence as u8) << 16,
            );
            for v in [
                cohesion,
                legitimacy,
                admin_capacity,
                military_org,
                ruler_skill,
            ] {
                h.int(v.raw());
            }
            h.int(*treasury);
            h.word(u64::from(*parent) << 32 | u64::from(*founded_tick));
            h.word(u64::from(*reign_years));
        }
        h.finish()
    }

    /// 將滅亡的勢力移到 `fallen`，並更新各地區的控制者位置。
    pub(crate) fn bury_fallen(&mut self) {
        if self.polities.iter().all(|p| p.status != Status::Extinct) {
            return;
        }
        let mut position = Vec::with_capacity(self.polities.len());
        let mut kept = 0;
        for p in &self.polities {
            position.push(kept);
            kept += u32::from(p.status != Status::Extinct);
        }
        self.fallen.extend(
            self.polities
                .extract_if(.., |p| p.status == Status::Extinct),
        );
        for c in &mut self.regions.controller {
            if let Some(new) = position.get(*c as usize) {
                *c = *new;
            }
        }
    }

    /// 每年結束時都必須成立的條件。
    pub fn check(&self) -> Result<(), LoadError> {
        let polities = &self.polities;
        let r = &self.regions;
        if r.population.iter().any(|v| *v < 0) {
            return Err(LoadError("人口為負"));
        }
        let share = |v: &Fx| *v >= Fx::ZERO && *v <= Fx::ONE;
        if !r.control.iter().chain(&r.loyalty).all(share)
            || !polities
                .iter()
                .all(|p| share(&p.cohesion) && share(&p.legitimacy) && share(&p.ruler_skill))
        {
            return Err(LoadError("比例超出 0 到 1"));
        }
        if polities.iter().any(|p| p.treasury < 0) {
            return Err(LoadError("財政存量為負"));
        }
        let mut land = alloc::vec![false; polities.len()];
        for &c in r.controller.iter().filter(|c| **c != NO_POLITY) {
            match land.get_mut(c as usize) {
                Some(has_land) => *has_land = true,
                None => return Err(LoadError("地區的控制者不存在")),
            }
        }
        for (i, (p, has_land)) in polities.iter().zip(land).enumerate() {
            if p.status == Status::Extinct || has_land != (p.status == Status::Active) {
                return Err(LoadError("勢力狀態與領土不符"));
            }
            if has_land && r.controller.get(p.capital as usize) != Some(&(i as u32)) {
                return Err(LoadError("勢力沒有控制自己的首都"));
            }
        }
        Ok(())
    }
}

impl Polity {
    /// 挫敗：凝聚力與合法性同時損失 `share` 的比例。
    pub(crate) fn shake(&mut self, share: Fx) {
        let kept = Fx::ONE - share.clamp(Fx::ZERO, Fx::ONE);
        self.cohesion = self.cohesion * kept;
        self.legitimacy = self.legitimacy * kept;
    }
}
