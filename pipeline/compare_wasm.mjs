// 比對原生版與 WASM 版每一年的狀態雜湊。
// 用法：node pipeline/compare_wasm.mjs [--world 檔案] [種子…]
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const wasm = readFileSync(`${root}/target/wasm32-unknown-unknown/release/sim_wasm.wasm`);
const { instance } = await WebAssembly.instantiate(wasm);
const sim = instance.exports;

function load(path, accept) {
  const bytes = readFileSync(`${root}/${path}`);
  const at = sim.input(bytes.length);
  new Uint8Array(sim.memory.buffer, at, bytes.length).set(bytes);
  if (!accept()) throw new Error(`WASM 不接受 ${path}`);
}
const seeds = process.argv.slice(2);
const world = seeds[0] === "--world" ? seeds.splice(0, 2)[1] : "data/toy/world.bin";
load(world, sim.load_world);
load("data/params.bin", sim.load_params);

if (!seeds.length) seeds.push("0", "1", "2", "42", "4294967296", "18446744073709551615");
for (const seed of seeds) {
  const native = execFileSync(`${root}/target/release/sim-cli`, ["hashes", "--world", world, "--seed", seed], {
    cwd: root,
    encoding: "utf8",
  })
    .trim()
    .split("\n")
    .slice(1);
  if (native.length !== 1000) throw new Error(`原生版只有 ${native.length} 年`);
  if (!sim.start(BigInt(seed))) throw new Error("WASM 無法開始");
  for (const line of native) {
    const [year, expected] = line.split(",");
    sim.step();
    const actual = BigInt.asUintN(64, sim.state_hash()).toString(16).padStart(16, "0");
    if (actual !== expected) {
      throw new Error(`種子 ${seed} 在 ${year} 年分歧：原生 ${expected}，WASM ${actual}`);
    }
  }
  console.log(`種子 ${seed}：1000 年全部相同`);
}
const runs = 5;
const begin = performance.now();
for (let i = 0; i < runs; i++) {
  sim.start(1n);
  for (let y = 0; y < 1000; y++) sim.step();
}
console.log(`WASM 單一世界平均 ${((performance.now() - begin) / runs).toFixed(1)} ms`);
