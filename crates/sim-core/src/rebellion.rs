//! 叛亂與分裂。新勢力都由此產生。
//!
//! 發難與響應的地區先全部決定，再把相連的地區合成一個新勢力，因此與走訪順序無關。

use alloc::vec::Vec;

use crate::record::{Event, RebellionFactors, TransferReason, TreasuryChange};
use crate::rng::{Subsystem, triangular, unit};
use crate::state::{Government, Polity, Status, Subsistence};
use crate::{Fx, Sim};

/// 單一地區每年發難的機率上限。
const REBEL_MAX: Fx = Fx::ratio(1, 2);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mood {
    Calm,
    /// 願意響應，但不會自己發難。
    Willing,
    Rising,
}

impl Sim<'_> {
    pub(crate) fn rebellion_and_new_polities(&mut self) {
        let mut moods = self.moods();
        for i in 0..moods.len() {
            if moods[i] == Mood::Rising {
                let group = self.gather(&mut moods, i);
                self.secede(&group);
            }
        }
        self.refresh_stale_distances();
    }

    fn factors(&self, region: usize, owner: &Polity) -> RebellionFactors {
        let q = &self.params;
        let r = &self.state.regions;
        RebellionFactors {
            food_stress: q.rebellion_food * self.food_stress[region],
            tax_burden: q.rebellion_tax * q.tax_rate,
            weak_control: q.rebellion_control * (Fx::ONE - r.control[region]),
            identity_gap: q.rebellion_identity * (Fx::ONE - r.loyalty[region]),
            legitimacy: q.rebellion_legitimacy * owner.legitimacy,
            garrison: q.rebellion_garrison * r.control[region] * owner.cohesion,
        }
    }

    fn moods(&self) -> Vec<Mood> {
        let mut moods: Vec<Mood> = (0..self.world.sites.len())
            .map(|i| {
                let c = self.state.regions.controller[i];
                let Some(owner) = self.state.polities.get(c as usize) else {
                    return Mood::Calm;
                };
                if owner.capital as usize == i {
                    return Mood::Calm;
                }
                let anger = self.factors(i, owner).score() - self.params.rebellion_threshold;
                if anger <= Fx::ZERO {
                    return Mood::Calm;
                }
                let id = self.world.sites[i].id;
                let chance = (anger * self.params.rebellion_rate).min(REBEL_MAX);
                if unit(self.draw(Subsystem::Rebellion, id, 0)) < chance {
                    Mood::Rising
                } else if unit(self.draw(Subsystem::Rebellion, id, 1)) < self.params.rebellion_join
                {
                    Mood::Willing
                } else {
                    Mood::Calm
                }
            })
            .collect();
        for t in &self.record.transfers {
            let i = self.world.sites.binary_search_by_key(&t.region, |s| s.id);
            moods[i.expect("紀錄中的地區必定存在")] = Mood::Calm;
        }
        moods
    }

    /// 取出與 `first` 同屬一國、且由發難或響應地區相連的整個區塊。
    fn gather(&self, moods: &mut [Mood], first: usize) -> Vec<usize> {
        let controller = &self.state.regions.controller;
        let mut group = alloc::vec![first];
        moods[first] = Mood::Calm;
        let mut next = 0;
        while next < group.len() {
            for e in self.world.edges(group[next]) {
                let j = e.to as usize;
                if moods[j] != Mood::Calm && controller[j] == controller[first] {
                    moods[j] = Mood::Calm;
                    group.push(j);
                }
            }
            next += 1;
        }
        group.sort_unstable();
        group
    }

    fn secede(&mut self, group: &[usize]) {
        let r = &self.state.regions;
        let old = r.controller[group[0]] as usize;
        let owner = &self.state.polities[old];
        let scored = |&i: &usize| (self.factors(i, owner), i);
        // 同分時取陣列中較前的地區
        let (factors, angriest) = group
            .iter()
            .map(scored)
            .reduce(|a, b| if b.0.score() > a.0.score() { b } else { a })
            .expect("區塊至少有一個地區");
        let capital = group
            .iter()
            .copied()
            .reduce(|a, b| {
                if r.population[b] > r.population[a] {
                    b
                } else {
                    a
                }
            })
            .expect("區塊至少有一個地區");
        let parent = owner.key;
        let p = self.found(capital, group.len(), old);
        self.record.events.push(Event::Rebellion {
            parent,
            polity: self.state.key_of(p),
            region: self.world.sites[angriest].id,
            regions: group.len() as u32,
            factors,
        });
        for &i in group {
            self.join(i, p);
        }
    }

    fn join(&mut self, region: usize, polity: u32) {
        self.transfer(region, polity, TransferReason::Rebellion);
        let r = &mut self.state.regions;
        r.conquest[region] = Fx::ZERO;
        r.loyalty[region] = self.state.polities[polity as usize].cohesion;
    }

    /// 建立新勢力並傳回陣列位置。行政與軍事能力以前身為準，加上隨機變動。
    fn found(&mut self, capital: usize, regions: usize, parent: usize) -> u32 {
        // docs/DECISIONS.md 的 D03
        let key = 1 << 31 | self.state.tick << 20 | self.world.sites[capital].id;
        let vary = |index| {
            Fx::ONE
                + triangular(self.draw(Subsystem::Founding, key, index))
                    * self.params.founding_variation.min(REBEL_MAX)
        };
        let limit = |v: Fx| v.clamp(Fx::ratio(1, 10), Fx::from_int(1000));
        let model = &self.state.polities[parent];
        let polity = Polity {
            key,
            status: Status::Active,
            capital: capital as u32,
            government: match (model.subsistence, regions) {
                (Subsistence::Nomadic, _) => Government::TribalLeague,
                (_, 1) => Government::CityState,
                _ => Government::Kingdom,
            },
            subsistence: model.subsistence,
            cohesion: (self.params.founding_cohesion * vary(0)).clamp(Fx::ZERO, Fx::ONE),
            legitimacy: Fx::ratio(1, 2),
            admin_capacity: limit(model.admin_capacity * vary(1)),
            military_org: limit(model.military_org * vary(2)),
            ruler_skill: unit(self.draw(Subsystem::Founding, key, 3)),
            treasury: 0,
            reign_years: 0,
            parent: model.key,
            founded_tick: self.state.tick,
        };
        self.state.polities.push(polity);
        self.record.treasury.push(TreasuryChange::new(key));
        self.stale.push(true);
        self.state.polities.len() as u32 - 1
    }
}
