// 將模擬核心逐年輸出的數字整理成播放器使用的 History。數字格式見 crates/sim-wasm/src/lib.rs。
import { yearLabel } from "./format";
import type { Entry, Polity, Route, Site, Standing } from "./protocol";

const SLOTS = 3;
const REASONS = ["糧食壓力", "稅負", "統治薄弱", "認同落差"];

export function readMap(data: Float64Array) {
  const [siteCount = 0, routeCount = 0] = data;
  const at = (i: number) => data[i] ?? 0;
  const sites: Site[] = Array.from({ length: siteCount }, (_, i) => {
    const o = 2 + i * 5;
    return { id: at(o), terrain: at(o + 1), x: at(o + 2), y: at(o + 3) };
  });
  const routes: Route[] = Array.from({ length: routeCount }, (_, i) => {
    const o = 2 + siteCount * 5 + i * 3;
    return { a: at(o), b: at(o + 1), kind: at(o + 2) };
  });
  return { sites, routes };
}

/**
 * 決定哪些勢力在地圖上有顏色。顏色跟著勢力走，不隨名次變動；
 * 只有滅亡，或另一個灰色勢力已是它兩倍大時，才讓出顏色。
 */
class Palette {
  private held: number[] = Array(SLOTS).fill(-1);

  assign(standings: Standing[]) {
    const size = new Map(standings.map((s) => [s.polity, s.regions]));
    for (const next of standings) {
      if (this.held.includes(next.polity)) continue;
      const sizes = this.held.map((p) => size.get(p) ?? 0);
      const smallest = Math.min(...sizes);
      if (next.regions <= smallest * 2) break;
      this.held[sizes.indexOf(smallest)] = next.polity;
    }
    for (const s of standings) s.slot = this.held.indexOf(s.polity);
  }
}

export class Recorder {
  readonly polities: Polity[] = [];
  readonly years: number[] = [];
  readonly standings: Standing[][] = [];
  readonly entries: Entry[] = [];
  readonly owners: Int32Array;
  readonly control: Float32Array;
  private readonly indexOfKey = new Map<number, number>();
  private readonly indexOfRegion: Map<number, number>;
  private readonly nameCounts = new Map<string, number>();
  private readonly palette = new Palette();
  /** 各勢力已達成的規模門檻 */
  private readonly milestones = new Map<number, number>();
  /** 至少多大才算大國，用來篩選事件 */
  private readonly major: number;

  constructor(
    private readonly sites: Site[],
    private readonly names: Record<string, string>,
    frames: number,
  ) {
    this.owners = new Int32Array(frames * sites.length);
    this.control = new Float32Array(frames * sites.length);
    this.indexOfRegion = new Map(sites.map((s, i) => [s.id, i]));
    this.major = Math.max(4, sites.length * 0.08);
  }

  add(data: Float64Array) {
    const at = (i: number) => data[i] ?? 0;
    const [year, regionCount, polityCount, eventCount] = [at(0), at(1), at(2), at(3)];
    const frame = this.years.length;
    this.years.push(year);

    const standings: Standing[] = [];
    const byPolity = new Map<number, Standing>();
    const polityStart = 4 + regionCount * 3;
    for (let i = 0; i < polityCount; i++) {
      const o = polityStart + i * 10;
      const capital = at(o + 3);
      const standing: Standing = {
        polity: this.register(at(o), at(o + 1), at(o + 2), capital),
        regions: 0,
        population: 0,
        capital: this.indexOfRegion.get(capital) ?? -1,
        control: 0,
        cohesion: at(o + 5),
        legitimacy: at(o + 6),
        skill: at(o + 8),
        treasury: at(o + 9),
        slot: -1,
      };
      standings.push(standing);
      byPolity.set(standing.polity, standing);
    }

    for (let i = 0; i < regionCount; i++) {
      const o = 4 + i * 3;
      const polity = this.indexOfKey.get(at(o)) ?? -1;
      const [population, control] = [at(o + 1), at(o + 2)];
      this.owners[frame * regionCount + i] = polity;
      this.control[frame * regionCount + i] = control;
      const standing = byPolity.get(polity);
      if (standing) {
        standing.regions++;
        standing.population += population;
        standing.control += control * population;
      }
    }
    for (const s of standings) s.control /= Math.max(1, s.population);
    standings.sort((a, b) => b.regions - a.regions || b.population - a.population || a.polity - b.polity);
    this.palette.assign(standings);
    this.standings.push(standings);

    const eventStart = polityStart + polityCount * 10;
    for (let i = 0; i < eventCount; i++) {
      this.event(frame, data.subarray(eventStart + i * 9, eventStart + (i + 1) * 9));
    }
    for (const s of standings) this.grow(frame, s);
  }

  private register(key: number, parent: number, foundedYear: number, capital: number) {
    const known = this.indexOfKey.get(key);
    if (known !== undefined) return known;
    const index = this.polities.length;
    this.indexOfKey.set(key, index);
    // 起自同一首都的勢力依先後編號，名稱才不會重複
    const base = this.names[key] ? `${this.names[key]}國` : `第 ${capital} 區勢力`;
    const count = (this.nameCounts.get(base) ?? 0) + 1;
    this.nameCounts.set(base, count);
    this.polities.push({
      name: count > 1 ? `${base} ${count}` : base,
      parent: this.indexOfKey.get(parent) ?? -1,
      foundedYear,
      peak: 0,
    });
    return index;
  }

  private name(polity: number) {
    return this.polities[polity]?.name ?? "";
  }

  private event(frame: number, e: Float64Array) {
    const at = (i: number) => e[i] ?? 0;
    const polity = this.indexOfKey.get(at(1)) ?? -1;
    const region = this.indexOfRegion.get(at(3)) ?? -1;
    const big = (p: number) => (this.polities[p]?.peak ?? 0) >= this.major;
    if (at(0) === 1 && big(polity)) {
      this.entries.push({
        frame,
        kind: "capital",
        polity,
        region,
        text: `${this.name(polity)}失去首都，遷往第 ${at(3)} 區。`,
      });
    } else if (at(0) === 2 && big(polity)) {
      const { foundedYear, peak } = this.polities[polity]!;
      this.entries.push({
        frame,
        kind: "fall",
        polity,
        region: -1,
        text: `${this.name(polity)}滅亡。`,
        detail: `起自${yearLabel(foundedYear)}，最盛時有 ${peak} 區。`,
      });
    } else if (at(0) === 3 && at(4) >= 3) {
      const parent = this.indexOfKey.get(at(2)) ?? -1;
      const parts = REASONS.map((label, i) => ({ label, value: at(5 + i) }));
      const total = parts.reduce((sum, p) => sum + p.value, 0) || 1;
      const main = parts.sort((a, b) => b.value - a.value).slice(0, 2);
      this.entries.push({
        frame,
        kind: "split",
        polity,
        region,
        text: `${at(4)} 個地區脫離${this.name(parent)}，成立${this.name(polity)}。`,
        detail: `主因：${main.map((p) => `${p.label} ${Math.round((p.value / total) * 100)}%`).join("、")}`,
      });
    }
  }

  private grow(frame: number, s: Standing) {
    const polity = this.polities[s.polity]!;
    polity.peak = Math.max(polity.peak, s.regions);
    const reached = [1 / 4, 1 / 2, 3 / 4].filter((share) => s.regions >= share * this.sites.length).length;
    if (reached > (this.milestones.get(s.polity) ?? 0)) {
      this.milestones.set(s.polity, reached);
      this.entries.push({
        frame,
        kind: "rise",
        polity: s.polity,
        region: s.capital,
        text: `${polity.name}控制全境${["四分之一", "一半", "四分之三"][reached - 1]}的地區。`,
      });
    }
  }
}
