import { Recorder, readMap } from "./history";
import type { Reply, Request } from "./protocol";

type SimExports = {
  memory: WebAssembly.Memory;
  input(length: number): number;
  output(): number;
  load_world(): number;
  load_params(): number;
  start(seed: bigint): number;
  step(): number;
  state_hash(): bigint;
  map(): number;
  frame(): number;
  version(): number;
  version_len(): number;
};

const YEARS = 1000;
const GOLDEN_SEED = 1n;

async function fetchFile(base: string, name: string) {
  const response = await fetch(new URL(`sim/${name}`, base));
  if (!response.ok) throw new Error(`無法下載 ${name}（${response.status}）`);
  return response;
}

async function prepare(base: string) {
  const [wasm, world, params, names, golden] = await Promise.all([
    fetchFile(base, "sim.wasm").then((r) => r.arrayBuffer()),
    fetchFile(base, "world.bin").then((r) => r.arrayBuffer()),
    fetchFile(base, "params.bin").then((r) => r.arrayBuffer()),
    fetchFile(base, "names.json").then((r) => r.json() as Promise<Record<string, string>>),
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
  const version = new TextDecoder().decode(
    new Uint8Array(sim.memory.buffer, sim.version(), sim.version_len()),
  );
  return { sim, names, goldenHashes, version };
}

function simulate(
  { sim, names, goldenHashes, version }: Awaited<ReturnType<typeof prepare>>,
  seed: string,
): Reply {
  // 記憶體可能在每次呼叫後搬動，所以每次都重新取得
  const output = (length: number) => new Float64Array(sim.memory.buffer, sim.output(), length);

  const begin = performance.now();
  sim.start(BigInt(seed));
  for (let i = 0; i < YEARS; i++) sim.step();
  const milliseconds = performance.now() - begin;

  const { sites, routes } = readMap(output(sim.map()));
  const recorder = new Recorder(sites, names, YEARS + 1);
  sim.start(BigInt(seed));
  recorder.add(output(sim.frame()));
  let matched = 0;
  let hash = "";
  for (let i = 0; i < YEARS; i++) {
    sim.step();
    recorder.add(output(sim.frame()));
    hash = BigInt.asUintN(64, sim.state_hash()).toString(16).padStart(16, "0");
    if (hash === goldenHashes[i]) matched++;
  }
  const { polities, years, owners, control, standings, entries } = recorder;
  return {
    ok: true,
    history: {
      version,
      seed,
      sites,
      routes,
      polities,
      years,
      owners,
      control,
      standings,
      entries,
      milliseconds,
      hash,
      matched: BigInt(seed) === GOLDEN_SEED ? matched : null,
    },
  };
}

let ready: ReturnType<typeof prepare> | undefined;

self.onmessage = async ({ data }: MessageEvent<Request>) => {
  let reply: Reply;
  try {
    reply = simulate(await (ready ??= prepare(data.base)), data.seed);
  } catch (error) {
    ready = undefined;
    reply = { ok: false, seed: data.seed, message: error instanceof Error ? error.message : String(error) };
  }
  self.postMessage(reply);
};
