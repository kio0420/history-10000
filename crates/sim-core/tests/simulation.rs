use std::collections::BTreeMap;

use sim_core::record::{Event, TransferReason};
use sim_core::rng::{Subsystem, draw};
use sim_core::rule::refresh_distance;
use sim_core::state::{NO_POLITY, Polity, State};
use sim_core::{Fx, MODEL_VERSION, Params, Sim, World};

const WORLD: &[u8] = include_bytes!("../../../data/toy/world.bin");
const PARAMS: &[u8] = include_bytes!("../../../data/params.bin");
const GOLDEN: &str = include_str!("../../../data/golden/toy-seed-1.csv");

/// world.bin 的檔頭與單一地區的長度，見 `World::from_bytes`。
const HEADER: usize = 28;
const REGION: usize = 51;
const POPULATION: usize = 25;

fn world() -> World {
    World::from_bytes(WORLD).unwrap()
}

fn params() -> Params {
    Params::from_bytes(PARAMS).unwrap()
}

/// 沒有戰爭與叛亂，各地互不影響。
fn peaceful() -> Params {
    Params {
        aggression: Fx::ZERO,
        rebellion_rate: Fx::ZERO,
        ..params()
    }
}

/// 各地區控制者的 `key`，與勢力在陣列中的位置無關。
fn owners(state: &State) -> Vec<u32> {
    let c = &state.regions.controller;
    c.iter().map(|c| state.key_of(*c)).collect()
}

fn by_key(state: &State) -> BTreeMap<u32, &Polity> {
    state.polities.iter().map(|p| (p.key, p)).collect()
}

fn run(world: &World, params: Params, seed: u64, years: u32) -> Vec<u64> {
    let mut sim = Sim::new(world, params, seed);
    (0..years)
        .map(|_| {
            sim.step();
            sim.state().hash()
        })
        .collect()
}

#[test]
fn toy_world_has_expected_shape() {
    let w = world();
    assert_eq!(w.sites.len(), 100);
    assert_eq!(w.start().polities.len(), 5);
    assert!((0..100).all(|i| !w.edges(i).is_empty()));

    let mut seen = [false; 100];
    let mut queue = vec![0];
    while let Some(i) = queue.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            queue.extend(w.edges(i).iter().map(|e| e.to as usize));
        }
    }
    assert!(seen.iter().all(|s| *s), "地圖必須連通");
}

#[test]
fn same_seed_gives_same_world_100_times() {
    let w = world();
    let first = run(&w, params(), 7, 1000);
    for _ in 1..100 {
        assert_eq!(run(&w, params(), 7, 1000), first);
    }
}

#[test]
fn seeds_and_years_differ() {
    let w = world();
    let mut all = run(&w, params(), 1, 1000);
    all.extend(run(&w, params(), 2, 1000));
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 2000);
}

/// 結果改變卻沒有提升模型版本時，這裡會失敗。
#[test]
fn matches_golden_hashes() {
    let mut lines = GOLDEN.lines();
    assert_eq!(
        lines.next().unwrap(),
        format!("# model={MODEL_VERSION} seed=1")
    );
    let w = world();
    let mut sim = Sim::new(&w, params(), 1);
    let mut years = 0;
    for line in lines {
        let year = sim.year();
        sim.step();
        assert_eq!(line, format!("{year},{:016x}", sim.state().hash()));
        years += 1;
    }
    assert_eq!(years, 1000);
}

#[test]
fn pausing_and_resuming_changes_nothing() {
    let w = world();
    let whole = run(&w, params(), 3, 600);
    let mut sim = Sim::new(&w, params(), 3);
    for _ in 0..250 {
        sim.step();
    }
    let mut sim = Sim::resume(&w, params(), 3, sim.into_state());
    for _ in 250..600 {
        sim.step();
    }
    assert_eq!(sim.state().hash(), whole[599]);
}

/// 改動一個地區的人口：每年的收成抽籤不變，且第一年只有鄰近的勢力可能受影響。
#[test]
fn remote_change_does_not_shift_randomness() {
    let mut data = WORLD.to_vec();
    let at = HEADER + 99 * REGION + POPULATION;
    let old = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    data[at..at + 4].copy_from_slice(&(old + 1000).to_le_bytes());
    let (wa, wb) = (world(), World::from_bytes(&data).unwrap());

    let start = wa.start();
    let mut near = vec![start.regions.controller[99]];
    near.extend(
        wa.edges(99)
            .iter()
            .map(|e| start.regions.controller[e.to as usize]),
    );
    for seed in 0..50 {
        let (mut a, mut b) = (Sim::new(&wa, params(), seed), Sim::new(&wb, params(), seed));
        a.step();
        b.step();
        for i in 0..5 {
            if !near.contains(&i) {
                let key = start.key_of(i);
                assert_eq!(by_key(a.state()).get(&key), by_key(b.state()).get(&key));
            }
        }
        for _ in 1..200 {
            a.step();
            b.step();
            assert_eq!(a.state().regions.harvest, b.state().regions.harvest);
        }
    }

    // 沒有戰爭與叛亂時，影響永遠不會離開該地區
    let (mut a, mut b) = (Sim::new(&wa, peaceful(), 5), Sim::new(&wb, peaceful(), 5));
    for _ in 0..200 {
        a.step();
        b.step();
        let (ra, rb) = (&a.state().regions, &b.state().regions);
        assert_eq!(ra.population[..99], rb.population[..99]);
        assert_ne!(ra.population[99], rb.population[99]);
    }
}

/// 亂數跟著勢力的 key，不跟著陣列位置，所以少了一國不會改變別國的統治者。
#[test]
fn removing_a_polity_keeps_other_rulers() {
    let w = world();
    let mut fewer = w.start().clone();
    fewer.polities.remove(0);
    for i in 0..fewer.regions.controller.len() {
        let c = &mut fewer.regions.controller[i];
        match *c {
            NO_POLITY => {}
            0 => {
                *c = NO_POLITY;
                fewer.regions.distance[i] = sim_core::state::UNREACHABLE;
            }
            _ => *c -= 1,
        }
    }
    fewer.check().unwrap();

    let mut a = Sim::new(&w, peaceful(), 11);
    let mut b = Sim::resume(&w, peaceful(), 11, fewer);
    for _ in 0..500 {
        a.step();
        b.step();
        let rulers = |s: &State| -> Vec<_> {
            let p = s.polities.iter().filter(|p| p.key != 1);
            p.map(|p| (p.key, p.ruler_skill, p.reign_years)).collect()
        };
        assert_eq!(rulers(a.state()), rulers(b.state()));
    }
}

/// 同時結算的意義：把勢力的排列順序倒過來，歷史完全不變。
#[test]
fn polity_order_gives_no_advantage() {
    let w = world();
    for seed in 0..20 {
        let mut reversed = w.start().clone();
        reversed.polities.reverse();
        let last = reversed.polities.len() as u32 - 1;
        for c in &mut reversed.regions.controller {
            if *c != NO_POLITY {
                *c = last - *c;
            }
        }
        let mut a = Sim::new(&w, params(), seed);
        let mut b = Sim::resume(&w, params(), seed, reversed);
        for _ in 0..300 {
            a.step();
            b.step();
            assert_eq!(owners(a.state()), owners(b.state()));
            assert_eq!(a.state().regions.population, b.state().regions.population);
            assert_eq!(by_key(a.state()), by_key(b.state()));
        }
    }
}

/// 人口、財政與領土的每一筆變動都能由當年的紀錄對帳。
#[test]
fn records_reconcile_with_state() {
    let w = world();
    let region_at = |id| w.sites.binary_search_by_key(&id, |s| s.id).unwrap();
    for seed in 0..20 {
        let mut sim = Sim::new(&w, params(), seed);
        for _ in 0..1000 {
            let before = sim.state().clone();
            sim.step();
            let (after, record) = (sim.state(), sim.record());

            for (i, change) in record.population.iter().enumerate() {
                let expected = before.regions.population[i] + change.natural + change.war;
                assert_eq!(after.regions.population[i], expected);
            }

            let (old, new) = (by_key(&before), by_key(after));
            let mut living = Vec::new();
            for change in &record.treasury {
                let had = old.get(&change.polity).map_or(0, |p| p.treasury);
                let has = new.get(&change.polity).map_or(0, |p| p.treasury);
                assert_eq!(had + change.total(), has);
                living.push(change.polity);
            }
            assert!(new.keys().all(|k| living.contains(k)));

            let mut land = owners(&before);
            for t in &record.transfers {
                let slot = &mut land[region_at(t.region)];
                assert_eq!(*slot, t.from);
                *slot = t.to;
            }
            assert_eq!(land, owners(after));

            // 領土變動與事件一致
            let taken = |e: &&Event| matches!(e, Event::Battle { taken: true, .. });
            let conquests = record.events.iter().filter(taken).count();
            let seceded: u32 = record
                .events
                .iter()
                .map(|e| match e {
                    Event::Rebellion {
                        regions, factors, ..
                    } => {
                        assert!(factors.score() > params().rebellion_threshold);
                        *regions
                    }
                    _ => 0,
                })
                .sum();
            let count = |r| record.transfers.iter().filter(|t| t.reason == r).count();
            assert_eq!(count(TransferReason::Conquest), conquests);
            assert_eq!(count(TransferReason::Rebellion), seceded as usize);
        }
    }
}

/// 只重算有變動的勢力，結果必須與全部重算相同。
#[test]
fn incremental_distances_match_full_recalculation() {
    let w = world();
    let mut sim = Sim::new(&w, params(), 4);
    for _ in 0..1000 {
        sim.step();
        let mut full = sim.state().clone();
        let everyone = vec![true; full.polities.len()];
        refresh_distance(&w, &mut full, &everyone);
        assert_eq!(full.regions.distance, sim.state().regions.distance);
    }
}

#[test]
fn polity_keys_are_never_reused() {
    let w = world();
    for seed in 0..50 {
        let mut sim = Sim::new(&w, params(), seed);
        for _ in 0..1000 {
            sim.step();
        }
        let s = sim.state();
        let mut keys: Vec<u32> = s.polities.iter().chain(&s.fallen).map(|p| p.key).collect();
        let total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), total);
        // 前身一定查得到，血統不會斷
        for p in s.polities.iter().chain(&s.fallen) {
            assert!(p.parent == NO_POLITY || keys.binary_search(&p.parent).is_ok());
        }
    }
}

/// M1 驗收：玩具世界看得到擴張、停滯與分裂。
#[test]
fn empires_expand_stall_and_split() {
    let w = world();
    let (mut stalled, mut split) = (0, 0);
    for seed in 0..20 {
        let mut sim = Sim::new(&w, params(), seed);
        let mut largest = 0;
        for _ in 0..1000 {
            sim.step();
            let mut held = BTreeMap::new();
            for k in owners(sim.state()).into_iter().filter(|k| *k != NO_POLITY) {
                *held.entry(k).or_insert(0) += 1;
            }
            largest = largest.max(held.into_values().max().unwrap());
            split += u32::from(
                sim.record()
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Rebellion { regions, .. } if *regions >= 3)),
            );
        }
        assert!(largest >= 20, "種子 {seed} 沒有勢力擴張");
        stalled += u32::from(largest < 90);
    }
    assert!(stalled >= 15, "多數世界的最大勢力應在統一全圖前停下");
    assert!(split >= 20, "應常見多個地區一起脫離");
}

#[test]
fn population_stays_near_capacity() {
    let w = world();
    let mut sim = Sim::new(&w, params(), 1);
    let land: i64 = w.sites.iter().map(|s| i64::from(s.base_land)).sum();
    for _ in 0..1000 {
        sim.step();
        assert!(sim.state().total_population() < land * 11 / 10);
    }
    assert!(sim.state().total_population() > land / 2);
}

/// 包含完全不合理的係數：不得崩潰、溢位或產生不合法的狀態。
#[test]
fn survives_extreme_params_in_1000_worlds() {
    let w = world();
    for seed in 0..1000 {
        let pick = |i| {
            let bits = draw(seed, 0, Subsystem::ZoneHarvest, i, 99);
            // 一半的係數介於 ±8，另一半可以是任何 64 位元數值，含上下限
            Fx::from_raw(match bits % 8 {
                0 => i64::MAX,
                1 => i64::MIN,
                2 | 3 => bits as i64,
                _ => bits as i64 >> 40,
            })
        };
        let mut index = 0;
        let p = Params::from_fn(|_| {
            index += 1;
            pick(index)
        });
        let mut sim = Sim::new(&w, p, seed);
        for _ in 0..100 {
            sim.step();
            sim.state().check().unwrap();
        }
    }
}

#[test]
fn damaged_files_are_rejected() {
    for cut in 0..WORLD.len() {
        assert!(World::from_bytes(&WORLD[..cut]).is_err());
    }
    for cut in 0..PARAMS.len() {
        assert!(Params::from_bytes(&PARAMS[..cut]).is_err());
    }
    // 任意竄改一個位元組：可以被接受或拒絕，但不得崩潰
    let mut data = WORLD.to_vec();
    for i in 0..data.len() {
        data[i] ^= 0xFF;
        let _ = World::from_bytes(&data);
        data[i] ^= 0xFF;
    }
    let extra = [WORLD, &[0]].concat();
    assert!(World::from_bytes(&extra).is_err());
}
