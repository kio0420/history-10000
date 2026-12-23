import { Delaunay } from "d3-delaunay";
import { type PointerEvent, useEffect, useMemo, useRef, useState } from "react";
import { percent } from "./format";
import { type History, MOUNTAIN, RIVER, SEA, type Site } from "./protocol";

export type Layer = "polity" | "control";

/** 相鄰地區的平均間距，用來決定海岸外框與各種符號的大小 */
function spacingOf(sites: Site[]) {
  const xs = sites.map((s) => s.x);
  const ys = sites.map((s) => s.y);
  const area = (Math.max(...xs) - Math.min(...xs)) * (Math.max(...ys) - Math.min(...ys));
  return Math.sqrt(area / sites.length);
}

/** 以地區中心切出多邊形。外圍加一圈看不見的點，讓邊緣地區自然收尾。 */
function shapesOf(sites: Site[]) {
  const gap = spacingOf(sites);
  const xs = sites.map((s) => s.x);
  const ys = sites.map((s) => s.y);
  const [left, right] = [Math.min(...xs) - gap, Math.max(...xs) + gap];
  const [top, bottom] = [Math.min(...ys) - gap, Math.max(...ys) + gap];
  const ring: [number, number][] = [];
  for (let x = left; x <= right; x += gap) ring.push([x, top], [x, bottom]);
  for (let y = top; y <= bottom; y += gap) ring.push([left, y], [right, y]);
  const delaunay = Delaunay.from([...sites.map((s): [number, number] => [s.x, s.y]), ...ring]);
  const voronoi = delaunay.voronoi([left - gap, top - gap, right + gap, bottom + gap]);
  const cells = sites.map((_, i) => new Path2D(voronoi.renderCell(i)));

  // 兩塊地共用的邊；`b` 大於等於地區數時是海岸
  const { halfedges, triangles } = delaunay;
  const center = (e: number): [number, number] => {
    const t = Math.floor(e / 3) * 2;
    return [voronoi.circumcenters[t]!, voronoi.circumcenters[t + 1]!];
  };
  const borders: { a: number; b: number; from: [number, number]; to: [number, number] }[] = [];
  halfedges.forEach((f, e) => {
    if (f <= e) return;
    const [a, b] = [triangles[e]!, triangles[f]!].sort((p, q) => p - q) as [number, number];
    if (a < sites.length) borders.push({ a, b, from: center(e), to: center(f) });
  });
  const box = { x: left + gap / 3, y: top + gap / 3, w: right - left - gap / 1.5, h: bottom - top - gap / 1.5 };
  return { delaunay, cells, borders, box, gap };
}

type Props = {
  history: History;
  frame: number;
  layer: Layer;
  selected: number;
  /** 事件要標示的地區；-1 為沒有 */
  marked: number;
  onSelect(polity: number): void;
};

export function MapView({ history, frame, layer, selected, marked, onSelect }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [width, setWidth] = useState(0);
  const [dark, setDark] = useState(() => matchMedia("(prefers-color-scheme: dark)").matches);
  const [hover, setHover] = useState<{ region: number; x: number; y: number }>();
  const { sites, routes } = history;
  const shapes = useMemo(() => shapesOf(sites), [sites]);
  const { box, gap } = shapes;
  const scale = width / box.w;

  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(entry!.contentRect.width));
    observer.observe(canvas.current!);
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    const update = () => setDark(scheme.matches);
    scheme.addEventListener("change", update);
    return () => {
      observer.disconnect();
      scheme.removeEventListener("change", update);
    };
  }, []);

  const start = frame * sites.length;
  const owner = (region: number) => history.owners[start + region] ?? -1;

  useEffect(() => {
    const el = canvas.current!;
    if (!width) return;
    const ratio = devicePixelRatio;
    el.width = Math.round(width * ratio);
    el.height = Math.round(box.h * scale * ratio);
    const g = el.getContext("2d")!;
    const style = getComputedStyle(el);
    const color = (name: string) => style.getPropertyValue(name).trim();
    const unit = 1 / scale;
    g.setTransform(scale * ratio, 0, 0, scale * ratio, -box.x * scale * ratio, -box.y * scale * ratio);
    g.lineCap = g.lineJoin = "round";

    const standings = history.standings[frame]!;
    const slots = new Map(standings.map((s) => [s.polity, s.slot]));
    const fills = [0, 1, 2].map((i) => color(`--series-${i + 1}`));
    const ramp = [0, 1, 2, 3, 4].map((i) => color(`--ramp-${i}`));
    const [land, other, ink, surface] = ["--land", "--other", "--ink", "--surface"].map(color) as [
      string, string, string, string,
    ];
    shapes.cells.forEach((cell, i) => {
      const polity = owner(i);
      if (polity < 0) g.fillStyle = land;
      else if (layer === "control") {
        const control = history.control[start + i] ?? 0;
        g.fillStyle = ramp[Math.min(4, Math.floor(control * 5))]!;
      } else g.fillStyle = fills[slots.get(polity) ?? -1] ?? other;
      g.fill(cell);
    });

    const stroke = (keep: (a: number, b: number) => boolean, style: string, size: number) => {
      g.strokeStyle = style;
      g.lineWidth = size * unit;
      g.beginPath();
      for (const { a, b, from, to } of shapes.borders) {
        if (keep(a, b)) {
          g.moveTo(...from);
          g.lineTo(...to);
        }
      }
      g.stroke();
    };
    const at = (i: number) => (i < sites.length ? owner(i) : -2);
    stroke((a, b) => at(a) === at(b), surface, 0.75);

    for (const [kind, name] of [[RIVER, "--river"], [SEA, "--muted"]] as const) {
      g.strokeStyle = color(name);
      g.lineWidth = (kind === RIVER ? 2.5 : 1.25) * unit;
      g.setLineDash(kind === SEA ? [5 * unit, 5 * unit] : []);
      for (const { a, b } of routes.filter((r) => r.kind === kind)) {
        const [p, q] = [sites[a]!, sites[b]!];
        g.beginPath();
        g.moveTo(p.x, p.y);
        // 海路繞到圖外側，不壓在陸地上
        if (kind === SEA) g.quadraticCurveTo((p.x + q.x) / 2, Math.max(p.y, q.y) + gap, q.x, q.y);
        else g.lineTo(q.x, q.y);
        g.stroke();
      }
    }
    g.setLineDash([]);
    g.fillStyle = ink;
    g.globalAlpha = 0.4;
    for (const s of sites) {
      if (s.terrain !== MOUNTAIN) continue;
      const r = gap * 0.16;
      g.beginPath();
      g.moveTo(s.x - r, s.y + r * 0.7);
      g.lineTo(s.x, s.y - r * 0.8);
      g.lineTo(s.x + r, s.y + r * 0.7);
      g.fill();
    }
    g.globalAlpha = 1;

    stroke((a, b) => at(a) !== at(b), ink, 1.5);
    if (selected >= 0) stroke((a, b) => (at(a) === selected) !== (at(b) === selected), ink, 4);

    const size = Math.max(12, Math.min(15, gap * scale * 0.3));
    g.font = `600 ${size * unit}px system-ui, "Noto Sans TC", sans-serif`;
    g.textAlign = "center";
    g.lineWidth = 3 * unit;
    g.strokeStyle = surface;
    for (const s of standings) {
      const home = sites[s.capital];
      if (!home) continue;
      g.fillStyle = ink;
      g.beginPath();
      g.arc(home.x, home.y, 4 * unit, 0, Math.PI * 2);
      g.stroke();
      g.fill();
    }
    // 大者優先，與已放的名稱重疊就略過；選取的勢力一定顯示
    const placed: { x: number; y: number; w: number }[] = [];
    const order = [...standings].sort((a, b) => Number(b.polity === selected) - Number(a.polity === selected));
    for (const s of order) {
      const home = sites[s.capital];
      if (!home || (s.regions < sites.length * 0.03 && s.polity !== selected)) continue;
      const name = history.polities[s.polity]!.name;
      const w = g.measureText(name).width / 2;
      const x = Math.max(box.x + w, Math.min(box.x + box.w - w, home.x));
      const y = home.y - 9 * unit;
      const height = size * unit * 1.3;
      if (placed.some((p) => Math.abs(p.x - x) < p.w + w && Math.abs(p.y - y) < height)) continue;
      placed.push({ x, y, w });
      g.strokeText(name, x, y);
      g.fillText(name, x, y);
    }

    const target = sites[marked];
    if (target) {
      g.beginPath();
      g.arc(target.x, target.y, gap * 0.42, 0, Math.PI * 2);
      g.strokeStyle = surface;
      g.lineWidth = 6 * unit;
      g.stroke();
      g.strokeStyle = ink;
      g.lineWidth = 2.5 * unit;
      g.stroke();
    }
  }, [history, frame, layer, selected, marked, width, dark, shapes]);

  const locate = (e: PointerEvent) => {
    const area = canvas.current!.getBoundingClientRect();
    const [x, y] = [e.clientX - area.left, e.clientY - area.top];
    const region = shapes.delaunay.find(x / scale + box.x, y / scale + box.y);
    return region < sites.length ? { region, x, y } : undefined;
  };

  const over = hover && owner(hover.region);
  return (
    <div className="map">
      <canvas
        ref={canvas}
        style={{ aspectRatio: `${box.w} / ${box.h}` }}
        role="img"
        aria-label="勢力地圖。各勢力的地區數與人口列在下方表格。"
        onPointerMove={(e) => setHover(locate(e))}
        onPointerLeave={() => setHover(undefined)}
        onClick={(e) => {
          const hit = locate(e as unknown as PointerEvent);
          onSelect(hit ? owner(hit.region) : -1);
        }}
      />
      {hover && (
        <div
          className="tip"
          style={{ left: Math.min(hover.x, width - 150), top: hover.y + 16 }}
        >
          <strong>{over! >= 0 ? history.polities[over!]!.name : "無主之地"}</strong>
          <span>
            第 {sites[hover.region]!.id} 區
            {over! >= 0 && `，控制力 ${percent(history.control[start + hover.region] ?? 0)}`}
          </span>
        </div>
      )}
    </div>
  );
}
