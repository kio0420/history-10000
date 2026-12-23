import type { Reply, Request } from "./protocol";

type SimExports = {
  memory: WebAssembly.Memory;
  input(length: number): number;
  load_world(): number;
  load_params(): number;
  start(seed: bigint): number;
  step(): number;
  state_hash(): bigint;
};

const YEARS = 1000;
const GOLDEN_SEED = 1n;

async function fetchFile(base: string, name: string) {
  const response = await fetch(new URL(`sim/${name}`, base));
  if (!response.ok) throw new Error(`無法下載 ${name}（${response.status}）`);
  return response;
}

async function prepare(base: string) {
  const [wasm, world, params, golden] = await Promise.all([
    fetchFile(base, "sim.wasm").then((r) => r.arrayBuffer()),
    fetchFile(base, "world.bin").then((r) => r.arrayBuffer()),
    fetchFile(base, "params.bin").then((r) => r.arrayBuffer()),
    fetchFile(base, "golden-seed-1.csv").then((r) => r.text()),
  ]);
  const { instance } = await WebAssembly.instantiate(wasm);
  const sim = instance.exports as unknown as SimExports;
  const load = (data: ArrayBuffer, accept: () => number) => {
    const at = sim.input(data.byteLength);
    new Uint8Array(sim.memory.buffer, at, data.byteLength).set(new Uint8Array(data));
    if (!accept()) throw new Error("世界或參數檔與模擬核心版本不符");
  };
  load(world, sim.load_world);
  load(params, sim.load_params);
  const goldenHashes = golden
    .trim()
    .split("\n")
    .slice(1)
    .map((line) => line.split(",")[1]);
  return { sim, goldenHashes };
}

let ready: ReturnType<typeof prepare> | undefined;

self.onmessage = async ({ data }: MessageEvent<Request>) => {
  const reply = (message: Reply) => self.postMessage(message);
  try {
    const { sim, goldenHashes } = await (ready ??= prepare(data.base));
    const seed = BigInt(data.seed);

    const begin = performance.now();
    sim.start(seed);
    for (let i = 0; i < YEARS; i++) sim.step();
    const milliseconds = performance.now() - begin;

    // 計時與逐年雜湊分開跑，雜湊的成本才不會算進單一世界耗時
    sim.start(seed);
    let matched = 0;
    let hash = "";
    for (let i = 0; i < YEARS; i++) {
      sim.step();
      hash = BigInt.asUintN(64, sim.state_hash()).toString(16).padStart(16, "0");
      if (hash === goldenHashes[i]) matched++;
    }
    reply({
      ok: true,
      seed: data.seed,
      years: YEARS,
      milliseconds,
      hash,
      matched: seed === GOLDEN_SEED ? matched : null,
    });
  } catch (error) {
    ready = undefined;
    reply({ ok: false, message: error instanceof Error ? error.message : String(error) });
  }
};
