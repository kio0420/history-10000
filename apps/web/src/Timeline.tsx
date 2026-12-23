import { useMemo, useState } from "react";
import { percent, yearLabel } from "./format";
import type { History } from "./protocol";

const HEIGHT = 64;

type Props = { history: History; frame: number; onSeek(frame: number): void };

/** 最大勢力占地的走勢，兼作可點選的時間軸。 */
export function Timeline({ history, frame, onSeek }: Props) {
  const last = history.years.length - 1;
  const [hover, setHover] = useState<number>();
  const shares = useMemo(
    () => history.standings.map((s) => (s[0]?.regions ?? 0) / history.sites.length),
    [history],
  );
  const line = useMemo(
    () => shares.map((v, i) => `${i ? "L" : "M"}${i} ${(HEIGHT * (1 - v)).toFixed(1)}`).join(""),
    [shares],
  );
  const shown = hover ?? frame;
  const leader = history.standings[shown]?.[0];

  return (
    <div className="timeline">
      <p className="caption">
        <span>最大勢力占全部地區的比例</span>
        <output>
          {yearLabel(history.years[shown]!)}：{leader && history.polities[leader.polity]!.name}{" "}
          {percent(shares[shown] ?? 0)}
        </output>
      </p>
      <svg
        viewBox={`0 0 ${last} ${HEIGHT}`}
        preserveAspectRatio="none"
        aria-hidden="true"
        onPointerMove={(e) => {
          const area = e.currentTarget.getBoundingClientRect();
          setHover(Math.max(0, Math.min(last, Math.round(((e.clientX - area.left) / area.width) * last))));
        }}
        onPointerLeave={() => setHover(undefined)}
        onClick={() => hover !== undefined && onSeek(hover)}
      >
        {[0, 0.5, 1].map((v) => (
          <line key={v} className="grid" x1={0} x2={last} y1={HEIGHT * v} y2={HEIGHT * v} />
        ))}
        <path d={line} />
        {hover !== undefined && <line className="hover" x1={hover} x2={hover} y1={0} y2={HEIGHT} />}
        <line className="now" x1={frame} x2={frame} y1={0} y2={HEIGHT} />
      </svg>
      <div className="marks" aria-hidden="true">
        {history.entries.map((e, i) => (
          <i key={i} className={e.kind} style={{ left: `${(e.frame / last) * 100}%` }} />
        ))}
      </div>
      <input
        type="range"
        min={0}
        max={last}
        value={frame}
        onChange={(e) => onSeek(e.target.valueAsNumber)}
        aria-label="年份"
        aria-valuetext={yearLabel(history.years[frame]!)}
      />
      <p className="ends" aria-hidden="true">
        <span>{yearLabel(history.years[0]!)}</span>
        <span>{yearLabel(history.years[last]!)}</span>
      </p>
    </div>
  );
}
