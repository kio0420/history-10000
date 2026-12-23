//! 戰爭。所有勢力依同一份年初局勢決定行動，再一起結算，因此結果與勢力的排列順序無關。
//!
//! 外交（T09）加入前，每個勢力每年最多發動一場戰事，目標是一個相鄰地區。

use alloc::vec::Vec;

use crate::record::{BattleFactors, Event, Transfer, TransferReason};
use crate::rng::{Subsystem, unit};
use crate::rule::{approach, refresh_distance, travel};
use crate::state::{NO_POLITY, Status};
use crate::world::Terrain;
use crate::{Fx, Sim};

const WIN_MIN: Fx = Fx::ratio(2, 100);
const WIN_MAX: Fx = Fx::ratio(98, 100);

#[derive(Clone, Default)]
struct Force {
    regions: i64,
    population: i64,
    soldiers: i64,
    /// 財政負擔得起的出征人數。
    marching: i64,
    /// 士兵 × 組織 × 凝聚力，尚未計入補給與地形。
    power: i64,
    /// 與其他勢力接壤的地區數。
    frontier: i64,
    /// 接壤勢力中最強者的軍力。
    rival: i64,
    considers_war: bool,
    fronts: u32,
    /// 當年士兵的損失比例。
    losses: Fx,
    shock: Fx,
}

struct Choice {
    attacker: usize,
    target: usize,
    weight: i64,
    power: i64,
    supply: Fx,
}

struct Attack {
    attacker: usize,
    target: usize,
    factors: BattleFactors,
    won: bool,
}

impl Sim<'_> {
    pub(crate) fn war(&mut self) {
        let mut forces = self.muster();
        let attacks = self.plan(&mut forces);
        self.settle(&mut forces, attacks);
        self.apply_losses(&forces);
        self.settle_capitals();
    }

    fn supply(&self, cost: u32) -> Fx {
        let burden = Fx::ONE + travel(cost) * self.params.supply_burden;
        Fx::ratio(Fx::ONE.raw(), burden.raw())
    }

    fn terrain(&self, region: usize) -> Fx {
        match self.world.sites[region].terrain {
            Terrain::Plain | Terrain::Steppe => Fx::ONE,
            Terrain::Hills => self.params.defense_hills,
            Terrain::Mountain => self.params.defense_mountain,
            Terrain::Desert => self.params.defense_desert,
        }
    }

    fn muster(&self) -> Vec<Force> {
        let r = &self.state.regions;
        let q = &self.params;
        let mut forces = alloc::vec![Force::default(); self.state.polities.len()];
        for (i, &c) in r.controller.iter().enumerate() {
            if c != NO_POLITY {
                let f = &mut forces[c as usize];
                f.regions += 1;
                f.population += r.population[i];
                f.soldiers += (q.mobilization.min(Fx::ONE) * r.control[i]).scale(r.population[i]);
            }
        }
        for (p, f) in self.state.polities.iter().zip(&mut forces) {
            if p.status == Status::Active {
                f.power = (p.military_org * p.cohesion).scale(f.soldiers);
                f.marching = f
                    .soldiers
                    .min(Fx::ratio(p.treasury, q.campaign_cost.raw().max(1)).raw());
                f.considers_war = f.marching > 0
                    && unit(self.draw(Subsystem::War, p.key, 0)) < q.aggression * p.cohesion;
            }
        }
        for (i, &c) in r.controller.iter().enumerate() {
            if c == NO_POLITY {
                continue;
            }
            let mut on_frontier = false;
            for e in self.world.edges(i) {
                let other = r.controller[e.to as usize];
                if other != c && other != NO_POLITY {
                    on_frontier = true;
                    let rival = forces[other as usize].power;
                    let f = &mut forces[c as usize];
                    f.rival = f.rival.max(rival);
                }
            }
            forces[c as usize].frontier += i64::from(on_frontier);
        }
        forces
    }

    /// 不計多線作戰的防守軍力。
    fn defense(&self, forces: &[Force], region: usize) -> i64 {
        let r = &self.state.regions;
        let c = r.controller[region];
        let base = if c == NO_POLITY {
            self.params.local_resistance.scale(r.population[region])
        } else {
            self.supply(r.distance[region])
                .scale(forces[c as usize].power)
        };
        self.terrain(region).scale(base)
    }

    /// 每個考慮出兵的勢力，在所有相鄰目標與「按兵不動」之間依分數加權抽選。
    fn plan(&self, forces: &mut [Force]) -> Vec<Attack> {
        let r = &self.state.regions;
        let mut options = Vec::new();
        let mut totals = alloc::vec![0_i64; forces.len()];
        for (i, &c) in r.controller.iter().enumerate() {
            if c == NO_POLITY || !forces[c as usize].considers_war {
                continue;
            }
            let attacker = c as usize;
            let f = &forces[attacker];
            for e in self.world.edges(i) {
                let target = e.to as usize;
                if r.controller[target] == c {
                    continue;
                }
                let supply = self.supply(r.distance[i].saturating_add(e.cost));
                let power = (supply * Fx::ratio(f.marching, f.soldiers)).scale(f.power);
                let chance = win_chance(power, self.defense(forces, target));
                let weight = (chance * chance).scale(r.population[target]);
                totals[attacker] += weight;
                options.push(Choice {
                    attacker,
                    target,
                    weight,
                    power,
                    supply,
                });
            }
        }

        // 抽籤值落在哪個選項的區間就選它；落在最後的空白區間表示按兵不動
        let mut remaining: Vec<i64> = forces
            .iter()
            .zip(&totals)
            .enumerate()
            .map(|(i, (f, total))| {
                if *total == 0 {
                    return i64::MAX;
                }
                let stay = self.params.caution.scale(f.population / f.regions);
                let key = self.state.polities[i].key;
                unit(self.draw(Subsystem::War, key, 1)).scale(total.saturating_add(stay))
            })
            .collect();
        let mut chosen = Vec::new();
        for o in options {
            let left = &mut remaining[o.attacker];
            if *left < 0 {
                continue;
            }
            *left -= o.weight;
            if *left < 0 {
                chosen.push(o);
            }
        }

        // 自己出征與遭受攻擊都算一條戰線，防守軍力由各戰線均分
        for o in &chosen {
            forces[o.attacker].fronts += 1;
            if let Some(f) = forces.get_mut(r.controller[o.target] as usize) {
                f.fronts += 1;
            }
        }
        chosen
            .into_iter()
            .map(|o| {
                let fronts = forces
                    .get(r.controller[o.target] as usize)
                    .map_or(1, |f| f.fronts);
                let defense_power = self.defense(forces, o.target) / i64::from(fronts);
                let chance = win_chance(o.power, defense_power);
                let key = self.state.polities[o.attacker].key;
                Attack {
                    attacker: o.attacker,
                    target: o.target,
                    won: unit(self.draw(Subsystem::War, key, 2)) < chance,
                    factors: BattleFactors {
                        win_chance: chance,
                        attack_power: o.power,
                        defense_power,
                        attack_supply: o.supply,
                        terrain: self.terrain(o.target),
                        fronts,
                    },
                }
            })
            .collect()
    }

    /// 數個勢力都攻下同一地時，依進攻軍力加權抽出取得者。
    fn new_owners(&self, attacks: &[Attack]) -> Vec<u32> {
        let mut totals = alloc::vec![0_i64; self.world.sites.len()];
        for a in attacks.iter().filter(|a| a.won) {
            totals[a.target] = totals[a.target].saturating_add(a.factors.attack_power.max(1));
        }
        let mut owners = alloc::vec![NO_POLITY; totals.len()];
        let mut left: Vec<i64> = totals;
        for (i, v) in left.iter_mut().enumerate().filter(|(_, v)| **v > 0) {
            *v = unit(self.draw(Subsystem::Contest, self.world.sites[i].id, 0)).scale(*v);
        }
        for a in attacks.iter().filter(|a| a.won) {
            if left[a.target] >= 0 {
                left[a.target] -= a.factors.attack_power.max(1);
                if left[a.target] < 0 {
                    owners[a.target] = a.attacker as u32;
                }
            }
        }
        owners
    }

    fn settle(&mut self, forces: &mut [Force], attacks: Vec<Attack>) {
        let owners = self.new_owners(&attacks);
        let q = &self.params;
        let half = Fx::ratio(1, 2);
        for a in &attacks {
            let old = self.state.regions.controller[a.target];
            let taken = owners[a.target] == a.attacker as u32;
            let chance = a.factors.win_chance;

            let f = &mut forces[a.attacker];
            let committed = Fx::ratio(f.marching, f.soldiers);
            f.losses = f.losses + q.casualty_rate * committed * (Fx::ONE - chance);
            if !a.won {
                f.shock = f.shock + q.failed_attack_shock * committed;
            }
            let cost = q
                .campaign_cost
                .scale(f.marching)
                .min(self.state.polities[a.attacker].treasury);
            self.state.polities[a.attacker].treasury -= cost;
            self.record.treasury[a.attacker].campaign -= cost;

            if let Some(f) = forces.get_mut(old as usize) {
                f.losses = f.losses
                    + Fx::ratio(
                        (q.casualty_rate * chance).raw(),
                        i64::from(a.factors.fronts),
                    );
                if taken {
                    let share = Fx::ratio(self.state.regions.population[a.target], f.population);
                    f.shock = f.shock + q.lost_land_shock * share;
                }
            }
            self.record.events.push(Event::Battle {
                attacker: self.state.polities[a.attacker].key,
                defender: self.state.key_of(old),
                region: self.world.sites[a.target].id,
                taken,
                factors: a.factors,
            });
        }

        for (p, f) in self.state.polities.iter_mut().zip(forces.iter()) {
            if p.status != Status::Active {
                continue;
            }
            // 強敵環伺的邊疆國家漸趨團結；大國的內地多，壓力被稀釋
            let threat = Fx::ratio(f.rival, f.power.max(1)).min(Fx::ONE);
            let pressure = Fx::ratio(f.frontier, f.regions) * threat;
            p.cohesion = approach(p.cohesion, Fx::ONE, q.cohesion_gain * pressure);
            p.cohesion = approach(
                p.cohesion,
                Fx::ZERO,
                q.cohesion_decay * (Fx::ONE - pressure),
            );
            p.shake(f.shock);
        }

        let (devastation, penalty) = (q.devastation.min(half), q.conquest_penalty);
        // 每場戰事都破壞當地；同一地遭多次攻打只計一次
        let mut fought: Vec<usize> = attacks.iter().map(|a| a.target).collect();
        fought.sort_unstable();
        fought.dedup();
        for i in fought {
            let r = &mut self.state.regions;
            let dead = devastation.scale(r.population[i]);
            r.population[i] -= dead;
            self.record.population[i].war -= dead;
            if owners[i] != NO_POLITY {
                self.transfer(i, owners[i], TransferReason::Conquest);
                let r = &mut self.state.regions;
                r.conquest[i] = penalty;
                r.loyalty[i] = Fx::ZERO;
                r.control[i] = Fx::ZERO;
            }
        }
    }

    /// 士兵的損失依各地出兵比例分攤。剛易手的地區控制力為 0，所以不分攤。
    fn apply_losses(&mut self, forces: &[Force]) {
        let r = &mut self.state.regions;
        for i in 0..r.population.len() {
            let Some(f) = forces.get(r.controller[i] as usize) else {
                continue;
            };
            let rate = self.params.mobilization.min(Fx::ONE) * r.control[i] * f.losses.min(Fx::ONE);
            let dead = rate.scale(r.population[i]);
            r.population[i] -= dead;
            self.record.population[i].war -= dead;
        }
    }

    /// 失去首都者遷都到人口最多的地區；失去全部領土者滅亡。
    fn settle_capitals(&mut self) {
        if self.record.transfers.is_empty() {
            return;
        }
        let r = &self.state.regions;
        let mut largest: Vec<Option<usize>> = alloc::vec![None; self.state.polities.len()];
        for (i, &c) in r.controller.iter().enumerate() {
            if let Some(best) = largest.get_mut(c as usize)
                && best.is_none_or(|b| r.population[i] > r.population[b])
            {
                *best = Some(i);
            }
        }
        for (i, p) in self.state.polities.iter_mut().enumerate() {
            if p.status != Status::Active || r.controller[p.capital as usize] == i as u32 {
                continue;
            }
            if let Some(best) = largest[i] {
                self.record.events.push(Event::CapitalMoved {
                    polity: p.key,
                    from: self.world.sites[p.capital as usize].id,
                    to: self.world.sites[best].id,
                });
                p.capital = best as u32;
                p.shake(self.params.capital_shock);
            } else {
                self.record.events.push(Event::PolityFell { polity: p.key });
                self.record.treasury[i].lost = -p.treasury;
                p.treasury = 0;
                p.status = Status::Extinct;
            }
        }
    }

    pub(crate) fn transfer(&mut self, region: usize, to: u32, reason: TransferReason) {
        let from = self.state.regions.controller[region];
        self.record.transfers.push(Transfer {
            region: self.world.sites[region].id,
            from: self.state.key_of(from),
            to: self.state.key_of(to),
            reason,
        });
        for c in [from, to] {
            if let Some(stale) = self.stale.get_mut(c as usize) {
                *stale = true;
            }
        }
        self.state.regions.controller[region] = to;
    }

    pub(crate) fn refresh_stale_distances(&mut self) {
        if !self.record.transfers.is_empty() {
            refresh_distance(self.world, &mut self.state, &self.stale);
        }
    }
}

/// 勝率由軍力比的平方決定，並限制在 2%–98%。
fn win_chance(attack: i64, defense: i64) -> Fx {
    let share = Fx::ratio(attack, attack.saturating_add(defense).max(1));
    let other = Fx::ONE - share;
    let (a, d) = (share * share, other * other);
    Fx::ratio(a.raw(), (a + d).raw()).clamp(WIN_MIN, WIN_MAX)
}

#[test]
fn win_chance_is_symmetric_and_bounded() {
    assert_eq!(win_chance(100, 100), Fx::ratio(1, 2));
    assert_eq!(win_chance(200, 100), Fx::ratio(4, 5));
    assert_eq!(win_chance(0, 100), WIN_MIN);
    assert_eq!(win_chance(i64::MAX, 0), WIN_MAX);
    assert_eq!(win_chance(0, 0), WIN_MIN);
}
