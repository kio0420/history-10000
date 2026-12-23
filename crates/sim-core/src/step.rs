//! 每年的執行順序。順序本身是模型的一部分，不得隨意調整。

use alloc::vec::Vec;

use crate::rng::{Subsystem, draw, triangular, unit};
use crate::state::Status;
use crate::{Fx, Params, State, World, calendar};

const HARVEST_MIN: Fx = Fx::ratio(3, 10);
const HARVEST_MAX: Fx = Fx::ratio(17, 10);
const CROWDING_MAX: Fx = Fx::from_int(4);
/// 機率不得為 0 或 1。
const CHANCE_MIN: Fx = Fx::ratio(1, 1000);
const CHANCE_MAX: Fx = Fx::ratio(95, 100);

/// 一個正在執行的世界。
#[derive(Clone, Debug)]
pub struct Sim<'w> {
    world: &'w World,
    params: Params,
    seed: u64,
    state: State,
}

impl<'w> Sim<'w> {
    pub fn new(world: &'w World, params: Params, seed: u64) -> Self {
        Self::resume(world, params, seed, world.start().clone())
    }

    /// 從已有的狀態繼續。亂數只取決於 `tick`，所以不需要另存亂數狀態。
    pub fn resume(world: &'w World, params: Params, seed: u64, state: State) -> Self {
        Sim {
            world,
            params,
            seed,
            state,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn into_state(self) -> State {
        self.state
    }

    /// 下一次 `step` 要模擬的年份。
    pub fn year(&self) -> i32 {
        calendar::year_of(self.world.start_year, self.state.tick)
    }

    pub fn step(&mut self) {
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

    fn draw(&self, subsystem: Subsystem, entity: u32, index: u32) -> u64 {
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

    fn population_and_disease(&mut self) {
        let r = &mut self.state.regions;
        for (i, site) in self.world.sites.iter().enumerate() {
            let capacity = (r.agriculture[i] * r.harvest[i]).scale(i64::from(site.base_land));
            let crowding = Fx::ratio(r.population[i], capacity).min(CROWDING_MAX);
            let growth = self.params.growth_rate * (Fx::ONE - crowding);
            let change = growth.scale(r.population[i]);
            r.population[i] = r.population[i].saturating_add(change).clamp(0, 1 << 42);
        }
    }

    /// T05
    fn taxes_and_spending(&mut self) {}

    /// T09
    fn institutions_and_technology(&mut self) {}

    /// 目前只有統治者更替；繼承爭議屬於 T09。
    fn succession_and_politics(&mut self) {
        for i in 0..self.state.polities.key.len() {
            if self.state.polities.status[i] != Status::Active {
                continue;
            }
            let key = self.state.polities.key[i];
            let reign = self.state.polities.reign_years[i];
            let chance = (self.params.succession_base
                + self.params.succession_per_year * Fx::from_int(i64::from(reign)))
            .clamp(CHANCE_MIN, CHANCE_MAX);
            if unit(self.draw(Subsystem::Succession, key, 0)) < chance {
                self.state.polities.ruler_skill[i] = unit(self.draw(Subsystem::Succession, key, 1));
                self.state.polities.reign_years[i] = 0;
            } else {
                self.state.polities.reign_years[i] = reign.saturating_add(1);
            }
        }
    }

    /// T09
    fn diplomacy(&mut self) {}

    /// T05
    fn war(&mut self) {}

    /// T05
    fn rebellion_and_new_polities(&mut self) {}

    fn record_and_check(&mut self) {
        self.state.tick += 1;
        debug_assert_eq!(self.state.check(), Ok(()));
    }
}
