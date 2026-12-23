//! 瀏覽器介面。只匯出整數函式，見 docs/DECISIONS.md 的 D08。
//!
//! 使用順序：`input(長度)` 取得位址並寫入 world.bin → `load_world()`；
//! 參數檔同樣處理後呼叫 `load_params()`；接著 `start(seed)`，再反覆 `step()`。
//! 傳回 `bool` 的函式以 1 代表成功；失敗時不改變既有狀態。

use std::cell::RefCell;

use sim_core::{Params, Sim, State, World};

#[derive(Default)]
struct Host {
    input: Vec<u8>,
    world: Option<World>,
    params: Option<Params>,
    seed: u64,
    state: Option<State>,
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
        h.state = Some(sim.into_state());
        true
    })
}

/// 目前狀態的雜湊；尚未 `start` 時為 0。
#[unsafe(no_mangle)]
pub extern "C" fn state_hash() -> u64 {
    with(|h| h.state.as_ref().map_or(0, State::hash))
}
