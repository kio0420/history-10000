//! 每年的執行順序。順序本身是模型的一部分，不得隨意調整。

use alloc::vec::Vec;

use crate::record::{Event, YearRecord};
use crate::rng::{Subsystem, draw, triangular, unit};
use crate::rule::approach;
use crate::state::Status;
use crate::{Fx, Params, State, World, calendar};

const HARVEST_MIN: Fx = Fx::ratio(3, 10);
const HARVEST_MAX: Fx = Fx::ratio(17, 10);
const CROWDING_MAX: Fx = Fx::from_int(4);
/// 機率不得為 0 或 1。
const CHANCE_MIN: Fx = Fx::ratio(1, 1000);
const CHANCE_MAX: Fx = Fx::ratio(95, 100);

/// 可模擬的年數上限：新勢力的 `key` 只留 11 個位元給 `tick`。
pub const MAX_YEARS: u32 = 1 << 11;

/// 一個正在執行的世界。
#[derive(Clone, Debug)]
pub struct Sim<'w> {
    pub(crate) world: &'w World,
    pub(crate) params: Params,
    seed: u64,
    pub(crate) state: State,
    pub(crate) record: YearRecord,
    /// 以下是年度內的暫存，每年重新計算，不屬於狀態。
    pub(crate) food_stress: Vec<Fx>,
    /// 當年領土或首都有變動、需要重算距離的勢力。
    pub(crate) stale: Vec<bool>,
}

impl<'w> Sim<'w> {
    pub fn new(world: &'w World, params: Params, seed: u64) -> Self {
        Self::resume(world, params, seed, world.start().clone())
    }

    /// 從已有的狀態繼續。亂數只取決於 `tick`，所以不需要另存亂數狀態。
    pub fn resume(world: &'w World, params: Params, seed: u64, state: State) -> Self {
        Sim {
            world,
            params: params.clamped(),
            seed,
            state,
            record: YearRecord::default(),
            food_stress: Vec::new(),
            stale: Vec::new(),
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// 最近一次 `step` 的事件與帳目。
    pub fn record(&self) -> &YearRecord {
        &self.record
    }

    pub fn into_state(self) -> State {
        self.state
    }

    pub fn into_parts(self) -> (State, YearRecord) {
        (self.state, self.record)
    }

    /// 下一次 `step` 要模擬的年份。
    pub fn year(&self) -> i32 {
        calendar::year_of(self.world.start_year, self.state.tick)
    }

    /// 前進一年。超過 `MAX_YEARS` 時中止，以免勢力編號重複。
    pub fn step(&mut self) {
        assert!(self.state.tick < MAX_YEARS, "超過可模擬的年數");
        let polities = self.state.polities.len();
        self.record
            .reset(self.world.sites.len(), &self.state.polities);
        self.stale.clear();
        self.stale.resize(polities, false);
        self.climate_and_harvest();
        self.population_and_disease();
        self.taxes_and_spending();
        self.institutions_and_technology();
        self.succession_and_politics();
        self.diplomacy();
        self.war();
        self.rebellion_and_new_polities();
        self.record_and_check();
    }

    pub(crate) fn draw(&self, subsystem: Subsystem, entity: u32, index: u32) -> u64 {
        draw(self.seed, self.state.tick, subsystem, entity, index)
    }

    fn climate_and_harvest(&mut self) {
        let zone_shock: Vec<Fx> = (0..self.world.zones)
            .map(|z| {
                triangular(self.draw(Subsystem::ZoneHarvest, z, 0)) * self.params.harvest_zone_shock
            })
            .collect();
        for (i, site) in self.world.sites.iter().enumerate() {
            let local = triangular(self.draw(Subsystem::RegionHarvest, site.id, 0))
                * self.params.harvest_local_shock;
            let last = self.state.regions.harvest[i] - Fx::ONE;
            let deviation =
                last * self.params.harvest_persistence + zone_shock[usize::from(site.zone)] + local;
            self.state.regions.harvest[i] = (Fx::ONE + deviation).clamp(HARVEST_MIN, HARVEST_MAX);
        }
    }

    /// 疾病屬於 T09。
    fn population_and_disease(&mut self) {
        self.food_stress.clear();
        let r = &mut self.state.regions;
        for (i, site) in self.world.sites.iter().enumerate() {
            let capacity = (r.agriculture[i] * r.harvest[i]).scale(i64::from(site.base_land));
            let crowding = Fx::ratio(r.population[i], capacity).min(CROWDING_MAX);
            let growth = self.params.growth_rate * (Fx::ONE - crowding);
            let change = growth.scale(r.population[i]);
            let after = r.population[i].saturating_add(change).clamp(0, 1 << 42);
            self.record.population[i].natural = after - r.population[i];
            r.population[i] = after;
            self.food_stress
                .push((crowding - Fx::ONE).clamp(Fx::ZERO, Fx::ONE));
        }
    }

    /// T09
    fn institutions_and_technology(&mut self) {}

    /// 繼承爭議屬於 T09。
    fn succession_and_politics(&mut self) {
        let half = Fx::ratio(1, 2);
        for i in 0..self.state.polities.len() {
            let p = &self.state.polities[i];
            if p.status != Status::Active {
                continue;
            }
            let (key, reign) = (p.key, p.reign_years);
            let chance = (self.params.succession_base
                + self.params.succession_per_year * Fx::from_int(i64::from(reign)))
            .clamp(CHANCE_MIN, CHANCE_MAX);
            let succeeded = unit(self.draw(Subsystem::Succession, key, 0)) < chance;
            let heir_skill = unit(self.draw(Subsystem::Succession, key, 1));

            let p = &mut self.state.polities[i];
            if succeeded {
                p.ruler_skill = heir_skill;
                p.reign_years = 0;
                let kept = Fx::ONE - self.params.succession_shock.min(Fx::ONE);
                p.legitimacy = p.legitimacy * kept;
                self.record.events.push(Event::RulerChanged {
                    polity: key,
                    reign_years: reign,
                });
            } else {
                p.reign_years = reign.saturating_add(1);
            }
            // 能力 0–1 的統治者，合法性長期趨向 0.25–0.75
            let goal = half * half + p.ruler_skill * half;
            p.legitimacy = approach(p.legitimacy, goal, self.params.legitimacy_rate);
        }
    }

    /// T09
    fn diplomacy(&mut self) {}

    fn record_and_check(&mut self) {
        self.state.bury_fallen();
        self.state.tick += 1;
        debug_assert_eq!(self.state.check(), Ok(()));
    }
}
