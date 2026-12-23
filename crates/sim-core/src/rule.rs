//! 統治負擔：首都距離、控制力、稅收與支出。

use alloc::{collections::BinaryHeap, vec::Vec};
use core::cmp::Reverse;

use crate::record::Event;
use crate::state::{NO_POLITY, Status, UNREACHABLE};
use crate::{Fx, Sim, State, World};

/// 統治者能力 0–1 讓行政能力在 0.75–1.25 倍之間變動。
const SKILL_FLOOR: Fx = Fx::ratio(3, 4);
const HALF: Fx = Fx::ratio(1, 2);

/// 移動成本換算成比例：1000 為 1。
pub(crate) fn travel(cost: u32) -> Fx {
    Fx::ratio(cost as i64, 1000)
}

/// 重算指定勢力境內每個地區到首都的距離，並清除無主之地的距離。
pub fn refresh_distance(world: &World, state: &mut State, stale: &[bool]) {
    let r = &mut state.regions;
    for (distance, &c) in r.distance.iter_mut().zip(&r.controller) {
        if c == NO_POLITY || stale[c as usize] {
            *distance = UNREACHABLE;
        }
    }
    let mut queue = BinaryHeap::new();
    for (p, _) in state.polities.iter().zip(stale).filter(|(_, s)| **s) {
        if p.status == Status::Active {
            r.distance[p.capital as usize] = 0;
            queue.push(Reverse((0, p.capital)));
        }
    }
    while let Some(Reverse((here, i))) = queue.pop() {
        let i = i as usize;
        if here > r.distance[i] {
            continue;
        }
        for e in world.edges(i) {
            let j = e.to as usize;
            let there = here.saturating_add(e.cost);
            if r.controller[j] == r.controller[i] && there < r.distance[j] {
                r.distance[j] = there;
                queue.push(Reverse((there, e.to)));
            }
        }
    }
}

impl Sim<'_> {
    pub(crate) fn taxes_and_spending(&mut self) {
        let q = &self.params;
        let r = &mut self.state.regions;
        let polities = &mut self.state.polities;
        // 每個勢力的有效行政能力與首都的認同群體。凝聚力歸零時，行政能力只剩一半
        let centers: Vec<(Fx, u16)> = polities
            .iter()
            .map(|p| {
                let admin = p.admin_capacity
                    * (SKILL_FLOOR + p.ruler_skill * HALF)
                    * (HALF + p.cohesion * HALF);
                (admin, r.identity[p.capital as usize])
            })
            .collect();

        for i in 0..r.population.len() {
            let c = r.controller[i];
            if c == NO_POLITY {
                r.control[i] = Fx::ZERO;
                continue;
            }
            let c = c as usize;
            let (admin, identity) = centers[c];
            let culture = if r.identity[i] == identity {
                Fx::ZERO
            } else {
                q.cultural_distance * (Fx::ONE - r.loyalty[i])
            };
            let control =
                (admin - travel(r.distance[i]) * q.travel_burden - culture - r.conquest[i])
                    .clamp(Fx::ZERO, Fx::ONE);
            r.control[i] = control;
            r.conquest[i] = (r.conquest[i] * q.conquest_memory).min(r.conquest[i]);

            let goal = control * (Fx::ONE + polities[c].legitimacy) * HALF;
            r.loyalty[i] = approach(r.loyalty[i], goal, q.loyalty_rate);

            let ledger = &mut self.record.treasury[c];
            let yield_share = q.tax_rate.min(Fx::ONE) * control * r.harvest[i].min(Fx::ONE);
            ledger.tax += yield_share.scale(r.population[i]);
            ledger.upkeep -= q.upkeep_rate.min(Fx::ONE).scale(r.population[i]);
        }

        for (p, ledger) in polities.iter_mut().zip(&mut self.record.treasury) {
            if p.status != Status::Active {
                continue;
            }
            ledger.court = -q.court_rate.min(Fx::ONE).scale(p.treasury);
            let balance = p.treasury + ledger.court + ledger.tax + ledger.upkeep;
            if balance < 0 {
                ledger.defaulted = -balance;
                p.shake(q.crisis_shock);
                self.record.events.push(Event::FiscalCrisis {
                    polity: p.key,
                    shortfall: -balance,
                });
            }
            p.treasury = balance.max(0);
        }
    }
}

/// 每年向目標靠近固定比例。
pub(crate) fn approach(now: Fx, goal: Fx, rate: Fx) -> Fx {
    now + (goal - now) * rate.min(Fx::ONE)
}
