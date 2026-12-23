//! 桌機指令列。批次執行（T10）尚未實作。

use std::error::Error;
use std::fmt::Write as _;
use std::time::Instant;

mod survey;

use sim_core::{MODEL_VERSION, Params, Sim, World, step::MAX_YEARS};

const USAGE: &str = "用法：
  sim-cli hashes [選項]   輸出每年結束時的狀態雜湊
  sim-cli bench [選項]    量測單一世界耗時
  sim-cli history [選項]  印出一個世界的重大事件
  sim-cli survey [選項]   從 --seed 起跑 --worlds 個世界，統計整體特徵

選項：
  --world <檔案>    預設 data/toy/world.bin
  --params <檔案>   預設 data/params.bin
  --seed <整數>     預設 1
  --years <整數>    預設 1000，上限 2048
  --worlds <整數>   預設 200，只用於 survey";

struct Options {
    world: String,
    params: String,
    seed: u64,
    years: u32,
    worlds: u32,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, Box<dyn Error>> {
    let mut o = Options {
        world: "data/toy/world.bin".into(),
        params: "data/params.bin".into(),
        seed: 1,
        years: 1000,
        worlds: 200,
    };
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} 缺少數值"))?;
        match flag.as_str() {
            "--world" => o.world = value,
            "--params" => o.params = value,
            "--seed" => o.seed = value.parse()?,
            "--years" => o.years = value.parse()?,
            "--worlds" => o.worlds = value.parse()?,
            _ => return Err(format!("不認識的選項 {flag}\n{USAGE}").into()),
        }
    }
    if o.years == 0 || o.years > MAX_YEARS || o.worlds == 0 {
        return Err(format!("年數須介於 1 與 {MAX_YEARS}，世界數須大於 0").into());
    }
    Ok(o)
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("無法讀取 {path}：{e}"))
}

fn hashes(world: &World, params: &Params, o: &Options) {
    let mut sim = Sim::new(world, params.clone(), o.seed);
    let mut out = format!("# model={MODEL_VERSION} seed={}\n", o.seed);
    for _ in 0..o.years {
        let year = sim.year();
        sim.step();
        writeln!(out, "{year},{:016x}", sim.state().hash()).expect("寫入字串不會失敗");
    }
    print!("{out}");
}

fn bench(world: &World, params: &Params, o: &Options) {
    for (label, hash_every_year) in [("只算最後雜湊", false), ("每年都算雜湊", true)] {
        let mut times: Vec<_> = (0..11)
            .map(|_| {
                let begin = Instant::now();
                let mut sim = Sim::new(world, params.clone(), o.seed);
                for _ in 0..o.years {
                    sim.step();
                    if hash_every_year {
                        std::hint::black_box(sim.state().hash());
                    }
                }
                std::hint::black_box(sim.state().hash());
                begin.elapsed()
            })
            .collect();
        times.sort();
        println!(
            "{} 地區 × {} 年，{label}：中位數 {:.2?}（最快 {:.2?}）",
            world.sites.len(),
            o.years,
            times[5],
            times[0]
        );
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let command = args.next();
    let run = match command.as_deref() {
        Some("hashes") => hashes,
        Some("bench") => bench,
        Some("history") => survey::history,
        Some("survey") => survey::survey,
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    let options = parse(args)?;
    let world = World::from_bytes(&read(&options.world)?)?;
    let params = Params::from_bytes(&read(&options.params)?)?;
    run(&world, &params, &options);
    Ok(())
}
