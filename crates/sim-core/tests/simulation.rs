use sim_core::rng::{Subsystem, draw};
use sim_core::state::Status;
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
    assert_eq!(w.start().polities.key.len(), 5);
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

/// 改動一個地區的人口，其他地區與所有勢力必須完全不受影響。
/// 加入戰爭與遷徙（T05）後影響會合理擴散，屆時改為只檢查尚未被波及的地區。
#[test]
fn remote_change_does_not_shift_randomness() {
    let mut data = WORLD.to_vec();
    let at = HEADER + 99 * REGION + POPULATION;
    let old = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    data[at..at + 4].copy_from_slice(&(old + 1000).to_le_bytes());

    let (a, b) = (world(), World::from_bytes(&data).unwrap());
    let (mut a, mut b) = (Sim::new(&a, params(), 5), Sim::new(&b, params(), 5));
    assert_ne!(a.state().hash(), b.state().hash());
    for _ in 0..200 {
        a.step();
        b.step();
        let (sa, sb) = (a.state(), b.state());
        assert_eq!(sa.regions.harvest, sb.regions.harvest);
        assert_eq!(sa.regions.population[..99], sb.regions.population[..99]);
        assert_eq!(sa.polities, sb.polities);
    }
    assert_ne!(
        a.state().regions.population[99],
        b.state().regions.population[99]
    );
}

/// 亂數跟著勢力的 key，不跟著陣列位置，所以少了一國不會影響別國。
#[test]
fn removing_a_polity_keeps_other_rulers() {
    let w = world();
    let full = w.start().clone();
    let mut fewer = full.clone();
    for c in &mut fewer.regions.controller {
        *c = match *c {
            sim_core::state::NO_POLITY | 0 => sim_core::state::NO_POLITY,
            i => i - 1,
        };
    }
    let p = &mut fewer.polities;
    p.key.remove(0);
    p.status.remove(0);
    p.capital.remove(0);
    p.government.remove(0);
    p.subsistence.remove(0);
    p.cohesion.remove(0);
    p.legitimacy.remove(0);
    p.admin_capacity.remove(0);
    p.military_org.remove(0);
    p.ruler_skill.remove(0);
    p.treasury.remove(0);
    p.reign_years.remove(0);
    p.parent.remove(0);
    p.founded_tick.remove(0);
    fewer.check().unwrap();

    let mut a = Sim::resume(&w, params(), 11, full);
    let mut b = Sim::resume(&w, params(), 11, fewer);
    for _ in 0..500 {
        a.step();
        b.step();
        let (pa, pb) = (&a.state().polities, &b.state().polities);
        assert_eq!(pa.ruler_skill[1..], pb.ruler_skill);
        assert_eq!(pa.reign_years[1..], pb.reign_years);
        assert_eq!(a.state().regions.population, b.state().regions.population);
    }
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
    assert!(sim.state().total_population() > land * 7 / 10);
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
        let p = Params {
            harvest_persistence: pick(0),
            harvest_zone_shock: pick(1),
            harvest_local_shock: pick(2),
            growth_rate: pick(3),
            succession_base: pick(4),
            succession_per_year: pick(5),
        };
        let mut sim = Sim::new(&w, p, seed);
        for _ in 0..100 {
            sim.step();
            sim.state().check().unwrap();
        }
        let p = &sim.state().polities;
        assert!(p.status.iter().all(|s| *s == Status::Active));
        assert!(p.ruler_skill.iter().all(|s| *s >= Fx::ZERO && *s < Fx::ONE));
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
