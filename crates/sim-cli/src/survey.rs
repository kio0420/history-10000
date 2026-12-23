//! 給開發者看的概況，用來檢查機制是否有作用。正式的統計屬於 T10 與 T11。

use sim_core::record::Event;
use sim_core::state::{NO_POLITY, Status};
use sim_core::{Params, Sim, State, World};

use crate::Options;

/// 每個勢力控制的地區數。
fn holdings(state: &State) -> Vec<u32> {
    let mut held = vec![0; state.polities.len()];
    for &c in state.regions.controller.iter().filter(|c| **c != NO_POLITY) {
        held[c as usize] += 1;
    }
    held
}

pub fn history(world: &World, params: &Params, o: &Options) {
    let mut sim = Sim::new(world, params.clone(), o.seed);
    let name = |key: u32| match key {
        NO_POLITY => "無主之地".to_string(),
        k if k < 1 << 31 => format!("勢力{k}"),
        k => format!("{}年起於{}的勢力", k >> 20 & 0x7FF, k & 0xF_FFFF),
    };
    for _ in 0..o.years {
        let year = sim.year();
        sim.step();
        for e in &sim.record().events {
            match *e {
                Event::PolityFell { polity } => println!("{year}：{}滅亡", name(polity)),
                Event::Rebellion {
                    parent,
                    polity,
                    region,
                    regions,
                    factors: f,
                } => {
                    let parts = [
                        ("糧食壓力", f.food_stress),
                        ("稅負", f.tax_burden),
                        ("統治薄弱", f.weak_control),
                        ("認同落差", f.identity_gap),
                    ];
                    let sum = parts.iter().map(|p| p.1.raw()).sum::<i64>().max(1);
                    let why: Vec<_> = parts
                        .iter()
                        .map(|(n, v)| format!("{n} {}%", v.raw() * 100 / sum))
                        .collect();
                    println!(
                        "{year}：{}失去 {regions} 區，{}成立（地區{region}：{}）",
                        name(parent),
                        name(polity),
                        why.join("、")
                    );
                }
                Event::CapitalMoved { polity, to, .. } => {
                    println!("{year}：{}失去首都，遷往地區{to}", name(polity));
                }
                _ => {}
            }
        }
        if sim.state().tick.is_multiple_of(50) {
            let mut held = holdings(sim.state());
            held.retain(|v| *v > 0);
            held.sort_unstable_by(|a, b| b.cmp(a));
            println!("—— {year}：各勢力地區數 {held:?}");
        }
    }
}

#[derive(Default)]
struct Totals {
    /// 每 10 年一次的抽樣。
    samples: f64,
    polities: f64,
    largest: f64,
    cohesion: f64,
    battles: f64,
    taken: f64,
    rebellions: f64,
    fallen: f64,
    crises: f64,
    lifetimes: Vec<u32>,
    /// 各世界曾出現的最大勢力占全部地區的比例。
    peaks: Vec<f64>,
    /// 各世界最大勢力從高峰跌到一半以下的次數。
    collapses: f64,
}

pub fn survey(world: &World, params: &Params, o: &Options) {
    let mut t = Totals::default();
    let regions = world.sites.len() as f64;
    for seed in (o.seed..).take(o.worlds as usize) {
        let mut sim = Sim::new(world, params.clone(), seed);
        let (mut peak, mut recent_peak) = (0.0_f64, 0.0_f64);
        for _ in 0..o.years {
            sim.step();
            let state = sim.state();
            for e in &sim.record().events {
                match e {
                    Event::Battle { taken, .. } => {
                        t.battles += 1.0;
                        t.taken += f64::from(u8::from(*taken));
                    }
                    Event::Rebellion { .. } => t.rebellions += 1.0,
                    Event::PolityFell { polity } => {
                        t.fallen += 1.0;
                        let p = state.fallen.iter().rev().find(|p| p.key == *polity);
                        t.lifetimes
                            .push(state.tick - p.expect("勢力必定存在").founded_tick);
                    }
                    Event::FiscalCrisis { .. } => t.crises += 1.0,
                    _ => {}
                }
            }
            if state.tick.is_multiple_of(10) {
                let largest = f64::from(holdings(state).into_iter().max().unwrap_or(0)) / regions;
                let active = state.polities.iter().filter(|p| p.status == Status::Active);
                let count = active.clone().count() as f64;
                t.samples += 1.0;
                t.polities += count;
                t.largest += largest;
                t.cohesion += active
                    .map(|p| p.cohesion.raw() as f64 / f64::from(1 << 20))
                    .sum::<f64>()
                    / count.max(1.0);
                peak = peak.max(largest);
                recent_peak = recent_peak.max(largest);
                if recent_peak >= 0.2 && largest <= recent_peak / 2.0 {
                    t.collapses += 1.0;
                    recent_peak = largest;
                }
            }
        }
        t.peaks.push(peak);
    }

    let worlds = f64::from(o.worlds);
    let centuries = worlds * f64::from(o.years) / 100.0;
    t.lifetimes.sort_unstable();
    t.peaks.sort_by(f64::total_cmp);
    let at = |share: f64, len: usize| ((len as f64 * share) as usize).min(len.saturating_sub(1));
    let life = |s| {
        t.lifetimes
            .get(at(s, t.lifetimes.len()))
            .copied()
            .unwrap_or(0)
    };
    let peak = |s| t.peaks[at(s, t.peaks.len())] * 100.0;
    println!("平均勢力數,{:.1}", t.polities / t.samples);
    println!("最大勢力平均占地%,{:.1}", t.largest / t.samples * 100.0);
    println!(
        "最大勢力高峰占地%（10/50/90 百分位）,{:.0}/{:.0}/{:.0}",
        peak(0.1),
        peak(0.5),
        peak(0.9)
    );
    println!("每世界大國崩解次數,{:.2}", t.collapses / worlds);
    println!("平均凝聚力,{:.2}", t.cohesion / t.samples);
    println!("每百年戰事,{:.1}", t.battles / centuries);
    println!("攻下比例%,{:.1}", t.taken / t.battles.max(1.0) * 100.0);
    println!("每百年叛亂,{:.1}", t.rebellions / centuries);
    println!("每百年滅亡,{:.1}", t.fallen / centuries);
    println!("每百年財政危機,{:.1}", t.crises / centuries);
    println!(
        "滅亡者壽命（50/90/99 百分位）,{}/{}/{}",
        life(0.5),
        life(0.9),
        life(0.99)
    );
}
