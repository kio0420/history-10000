// 將模擬核心與資料放進 public/sim。需先執行根目錄的 check.sh 或 README 的建置指令。
import { copyFileSync, mkdirSync } from "node:fs";

const root = new URL("../../", import.meta.url);
const out = new URL("public/sim/", import.meta.url);
mkdirSync(out, { recursive: true });
for (const [from, to] of [
  ["target/wasm32-unknown-unknown/release/sim_wasm.wasm", "sim.wasm"],
  ["data/toy/world.bin", "world.bin"],
  ["data/params.bin", "params.bin"],
  ["data/golden/toy-seed-1.csv", "golden-seed-1.csv"],
]) {
  copyFileSync(new URL(from, root), new URL(to, out));
}
