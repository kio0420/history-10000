export const MOUNTAIN = 2;
export const RIVER = 1;
export const SEA = 2;

export type Site = { id: number; terrain: number; x: number; y: number };
/** `a`、`b` 是地區的陣列位置 */
export type Route = { a: number; b: number; kind: number };

/** 曾經存在的勢力。陣列位置在整段歷史中固定不變。 */
export type Polity = {
  name: string;
  /** 前身的陣列位置；起始勢力為 -1 */
  parent: number;
  foundedYear: number;
  /** 最多曾控制幾個地區 */
  peak: number;
};

/** 某一年的一個勢力 */
export type Standing = {
  polity: number;
  regions: number;
  population: number;
  capital: number;
  /** 境內控制力依人口加權平均 */
  control: number;
  cohesion: number;
  legitimacy: number;
  skill: number;
  treasury: number;
  /** 地圖上的顏色 0–2；-1 為灰色 */
  slot: number;
};

export type Entry = {
  frame: number;
  kind: "split" | "fall" | "capital" | "rise";
  polity: number;
  /** 地圖上要標示的地區，陣列位置；沒有則為 -1 */
  region: number;
  text: string;
  detail?: string;
};

/** 一個世界的完整紀錄。第 0 格是起始狀態，第 n 格是第 n 年結束時。 */
export type History = {
  version: string;
  seed: string;
  sites: Site[];
  routes: Route[];
  polities: Polity[];
  years: number[];
  /** `owners[格 × 地區數 + 地區]`：勢力的陣列位置，無主為 -1 */
  owners: Int32Array;
  /** 與 `owners` 對應，0 到 1 */
  control: Float32Array;
  /** 每一格的勢力，依地區數由多到少 */
  standings: Standing[][];
  entries: Entry[];
  milliseconds: number;
  /** 最後一年的狀態雜湊 */
  hash: string;
  /** 與桌機版相同的年數；只有種子 1 附有桌機版紀錄，其他種子為 null */
  matched: number | null;
};

export type Request = { seed: string; base: string };
export type Reply = { ok: true; history: History } | { ok: false; seed: string; message: string };
