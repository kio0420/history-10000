//! 瀏覽器介面，直接匯出函式，見 docs/DECISIONS.md 的 D08。
//!
//! 使用順序：`input(長度)` 取得位址並寫入 world.bin → `load_world()`；
//! 參數檔同樣處理後呼叫 `load_params()`；接著 `start(seed)`，再反覆 `step()`。
//! 播放地圖時，`map()` 與 `frame()` 把資料寫進輸出區並傳回數字個數，位址由 `output()` 取得。
//! 傳回 `bool` 的函式以 1 代表成功；失敗時不改變既有狀態。

use std::cell::RefCell;

use sim_core::record::{Event, YearRecord};
use sim_core::state::NO_POLITY;
use sim_core::{Fx, MODEL_VERSION, Params, Sim, State, World, calendar};

#[derive(Default)]
struct Host {
    input: Vec<u8>,
    world: Option<World>,
    params: Option<Params>,
    seed: u64,
    state: Option<State>,
    record: YearRecord,
    /// 只供顯示，所以用 JavaScript 能直接讀取的浮點數；模擬本身不使用。
    output: Vec<f64>,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::default();
}

fn with<T>(f: impl FnOnce(&mut Host) -> T) -> T {
    HOST.with_borrow_mut(f)
}

/// 準備 `len` 位元組的輸入區並傳回位址。下次呼叫後舊位址失效。
#[unsafe(no_mangle)]
pub extern "C" fn input(len: usize) -> *mut u8 {
    with(|h| {
        h.input = vec![0; len];
        h.input.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn load_world() -> bool {
    with(|h| {
        let Ok(world) = World::from_bytes(&h.input) else {
            return false;
        };
        h.world = Some(world);
        h.state = None;
        true
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn load_params() -> bool {
    with(|h| {
        let Ok(params) = Params::from_bytes(&h.input) else {
            return false;
        };
        h.params = Some(params);
        h.state = None;
        true
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn start(seed: u64) -> bool {
    with(|h| {
        let (Some(world), Some(_)) = (&h.world, &h.params) else {
            return false;
        };
        h.seed = seed;
        h.state = Some(world.start().clone());
        h.record = YearRecord::default();
        true
    })
}

/// 前進一年。尚未 `start` 時傳回 0。
#[unsafe(no_mangle)]
pub extern "C" fn step() -> bool {
    with(|h| {
        let (Some(world), Some(params), Some(state)) = (&h.world, &h.params, h.state.take()) else {
            return false;
        };
        let mut sim = Sim::resume(world, params.clone(), h.seed, state);
        sim.step();
        let (state, record) = sim.into_parts();
        h.state = Some(state);
        h.record = record;
        true
    })
}

/// 目前狀態的雜湊；尚未 `start` 時為 0。
#[unsafe(no_mangle)]
pub extern "C" fn state_hash() -> u64 {
    with(|h| h.state.as_ref().map_or(0, State::hash))
}

#[unsafe(no_mangle)]
pub extern "C" fn version() -> *const u8 {
    MODEL_VERSION.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn version_len() -> usize {
    MODEL_VERSION.len()
}

/// 輸出區的位址。下次呼叫 `map()` 或 `frame()` 後失效。
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const f64 {
    with(|h| h.output.as_ptr())
}

fn fx(v: Fx) -> f64 {
    v.raw() as f64 / Fx::ONE.raw() as f64
}

/// 勢力的 `key`；沒有勢力時為 -1。
fn key(k: u32) -> f64 {
    if k == NO_POLITY { -1.0 } else { f64::from(k) }
}

/// 固定不變的地圖：`[地區數, 路線數]`，接著每個地區 5 個數字、每條路線 3 個數字。
#[unsafe(no_mangle)]
pub extern "C" fn map() -> usize {
    with(|h| {
        let Some(world) = &h.world else { return 0 };
        let n = world.sites.len();
        let lines = (0..n).flat_map(|i| {
            let edges = world.edges(i).iter().map(move |e| (i, e));
            edges.filter(|(i, e)| *i < e.to as usize)
        });
        let out = &mut h.output;
        out.clear();
        out.extend([n as f64, lines.clone().count() as f64]);
        for s in &world.sites {
            out.extend([s.id, s.terrain as u32].map(f64::from));
            out.extend([s.x, s.y].map(f64::from));
            out.push(f64::from(s.base_land));
        }
        for (i, e) in lines {
            out.extend([i as f64, f64::from(e.to), f64::from(e.kind as u8)]);
        }
        out.len()
    })
}

/// 目前狀態與最近一年的大事：`[年份, 地區數, 勢力數, 事件數]`，
/// 接著每個地區 3 個、每個勢力 10 個、每個事件 9 個數字。
/// 年份是剛結束的那一年；尚未 `step` 時是起始年。
#[unsafe(no_mangle)]
pub extern "C" fn frame() -> usize {
    with(|h| {
        let (Some(world), Some(state)) = (&h.world, &h.state) else {
            return 0;
        };
        let id = |i: u32| f64::from(world.sites[i as usize].id);
        let events: Vec<[f64; 9]> = h.record.events.iter().filter_map(encode).collect();
        let year = calendar::year_of(world.start_year, state.tick.saturating_sub(1));
        let r = &state.regions;

        let out = &mut h.output;
        out.clear();
        out.extend([
            f64::from(year),
            r.population.len() as f64,
            state.polities.len() as f64,
            events.len() as f64,
        ]);
        for i in 0..r.population.len() {
            let owner = key(state.key_of(r.controller[i]));
            out.extend([owner, r.population[i] as f64, fx(r.control[i])]);
        }
        for p in &state.polities {
            out.extend([
                key(p.key),
                key(p.parent),
                f64::from(calendar::year_of(world.start_year, p.founded_tick)),
                id(p.capital),
                f64::from(p.government as u8),
                fx(p.cohesion),
                fx(p.legitimacy),
                fx(p.admin_capacity),
                fx(p.ruler_skill),
                p.treasury as f64,
            ]);
        }
        out.extend(events.into_iter().flatten());
        out.len()
    })
}

/// `[種類, 勢力, 對方勢力, 地區, 地區數, 糧食壓力, 稅負, 統治薄弱, 認同落差]`。
/// 只輸出播放器會顯示的事件；用不到的欄位為 0。
fn encode(e: &Event) -> Option<[f64; 9]> {
    let mut out = [0.0; 9];
    match *e {
        Event::CapitalMoved { polity, to, .. } => {
            out[..4].copy_from_slice(&[1.0, key(polity), -1.0, f64::from(to)]);
        }
        Event::PolityFell { polity } => out[..3].copy_from_slice(&[2.0, key(polity), -1.0]),
        Event::Rebellion {
            parent,
            polity,
            region,
            regions,
            factors: f,
        } => {
            out = [
                3.0,
                key(polity),
                key(parent),
                f64::from(region),
                f64::from(regions),
                fx(f.food_stress),
                fx(f.tax_burden),
                fx(f.weak_control),
                fx(f.identity_gap),
            ];
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_match_state() {
        with(|h| {
            h.world = World::from_bytes(include_bytes!("../../../data/toy/world.bin")).ok();
            h.params = Params::from_bytes(include_bytes!("../../../data/params.bin")).ok();
        });
        assert_eq!(frame(), 0, "尚未開始時沒有畫面");
        assert_eq!(map(), with(|h| 2 + 100 * 5 + h.output[1] as usize * 3));
        assert!(start(1));

        let mut rebellions = 0;
        for tick in 0..=1000 {
            let len = frame();
            with(|h| {
                let (out, state) = (&h.output, h.state.as_ref().unwrap());
                assert_eq!(out.len(), len);
                let [regions, polities, events] = [1, 2, 3].map(|i| out[i] as usize);
                assert_eq!(len, 4 + regions * 3 + polities * 10 + events * 9);
                let people: f64 = (0..regions).map(|i| out[4 + i * 3 + 1]).sum();
                assert_eq!(people, state.total_population() as f64);
                let keys: Vec<f64> = (0..polities)
                    .map(|i| out[4 + regions * 3 + i * 10])
                    .collect();
                for i in 0..regions {
                    let owner = out[4 + i * 3];
                    assert!(owner == -1.0 || keys.contains(&owner));
                }
                rebellions += out[len - events * 9..]
                    .chunks(9)
                    .filter(|e| e[0] == 3.0)
                    .count();
                let year =
                    [-500.0, -500.0, 500.0][usize::from(tick > 0) + usize::from(tick == 1000)];
                if [0, 1, 1000].contains(&tick) {
                    assert_eq!(out[0], year);
                }
            });
            if tick < 1000 {
                assert!(step());
            }
        }
        assert!(rebellions > 50);
    }
}
