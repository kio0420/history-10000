import { useEffect, useMemo, useRef, useState } from "react";
import { people, percent, yearLabel } from "./format";
import { type Layer, MapView } from "./MapView";
import type { Entry, History, Standing } from "./protocol";
import { Timeline } from "./Timeline";

const SPEEDS = [5, 20, 60];
const KINDS: Record<Entry["kind"], string> = { split: "分裂", fall: "滅亡", capital: "遷都", rise: "崛起" };

function Swatch({ slot }: { slot: number }) {
  return <i className={`swatch slot${slot}`} aria-hidden="true" />;
}

/** 依畫面更新頻率前進，速度以「年／秒」計。 */
function usePlayback(last: number) {
  const [frame, setFrame] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState(20);
  const exact = useRef(0);
  const seek = (to: number) => {
    exact.current = to;
    setFrame(to);
  };

  useEffect(() => {
    if (!playing) return;
    let before = performance.now();
    let request = requestAnimationFrame(function advance(now) {
      // 分頁切到背景再回來時，不要一次跳過好幾百年
      exact.current += (Math.min(now - before, 100) / 1000) * speed;
      before = now;
      if (exact.current >= last) {
        exact.current = last;
        setPlaying(false);
      }
      setFrame(Math.floor(exact.current));
      request = requestAnimationFrame(advance);
    });
    return () => cancelAnimationFrame(request);
  }, [playing, speed, last]);

  const toggle = () => {
    if (!playing && frame >= last) seek(0);
    setPlaying(!playing);
  };
  return { frame, playing, speed, setSpeed, seek, toggle, pause: () => setPlaying(false) };
}

function Details({ history, standing, onSelect }: {
  history: History;
  standing: Standing;
  onSelect(polity: number): void;
}) {
  const polity = history.polities[standing.polity]!;
  const parent = history.polities[polity.parent];
  return (
    <dl>
      <div><dt>成立</dt><dd>{parent ? yearLabel(polity.foundedYear) : "起始勢力"}</dd></div>
      <div>
        <dt>前身</dt>
        <dd>
          {parent ? (
            <button className="link" onClick={() => onSelect(polity.parent)}>{parent.name}</button>
          ) : "無"}
        </dd>
      </div>
      <div><dt>人口</dt><dd>{people(standing.population)}</dd></div>
      <div><dt>地區</dt><dd>{standing.regions}</dd></div>
      <div><dt>平均控制力</dt><dd>{percent(standing.control)}</dd></div>
      <div><dt>凝聚力</dt><dd>{percent(standing.cohesion)}</dd></div>
      <div><dt>合法性</dt><dd>{percent(standing.legitimacy)}</dd></div>
      <div><dt>統治者能力</dt><dd>{percent(standing.skill)}</dd></div>
    </dl>
  );
}

export function Player({ history }: { history: History }) {
  const last = history.years.length - 1;
  const { frame, playing, speed, setSpeed, seek, toggle, pause } = usePlayback(last);
  const [layer, setLayer] = useState<Layer>("polity");
  const [selected, setSelected] = useState(-1);
  const [marked, setMarked] = useState<Entry>();
  const list = useRef<HTMLOListElement>(null);

  const standings = history.standings[frame]!;
  const current = standings.find((s) => s.polity === selected);
  const past = useMemo(
    () => history.entries.filter((e) => e.frame <= frame).length,
    [history, frame],
  );
  // 編年史跟著播放捲動，但只捲動清單本身，不移動頁面
  useEffect(() => {
    const items = list.current;
    const item = items?.children[past - 1] as HTMLElement | undefined;
    if (items) items.scrollTop = item ? item.offsetTop - items.clientHeight + item.offsetHeight : 0;
  }, [past]);

  const jump = (entry: Entry) => {
    pause();
    seek(entry.frame);
    setMarked(entry);
    setSelected(entry.polity);
  };
  const select = (polity: number) => setSelected(polity === selected ? -1 : polity);

  return (
    <div className="player">
      <section className="stage" aria-label="地圖">
        <div className="bar">
          <h2>{yearLabel(history.years[frame]!)}{frame === 0 && "初"}</h2>
          <fieldset className="choice">
            <legend>地圖顏色</legend>
            {([["polity", "勢力"], ["control", "控制力"]] as const).map(([value, label]) => (
              <label key={value}>
                <input type="radio" name="layer" checked={layer === value} onChange={() => setLayer(value)} />
                {label}
              </label>
            ))}
          </fieldset>
        </div>
        <MapView
          history={history}
          frame={frame}
          layer={layer}
          selected={selected}
          marked={marked?.frame === frame ? marked.region : -1}
          onSelect={select}
        />
        <p className="key">
          {layer === "polity" ? (
            <>
              <span><Swatch slot={0} /><Swatch slot={1} /><Swatch slot={2} />主要勢力，最多三個</span>
              <span><Swatch slot={-1} />其他勢力</span>
            </>
          ) : (
            <span className="ramp">控制力 0%<i /><i /><i /><i /><i />100%</span>
          )}
          <span><i className="swatch land" />無主之地</span>
          <span>● 首都</span>
          <span>▲ 山地</span>
        </p>
        <div className="controls">
          <button className="play" onClick={toggle}>
            {playing ? "暫停" : frame >= last ? "重播" : "播放"}
          </button>
          <button onClick={() => { pause(); seek(Math.max(0, frame - 1)); }} disabled={frame === 0}>前一年</button>
          <button onClick={() => { pause(); seek(Math.min(last, frame + 1)); }} disabled={frame === last}>後一年</button>
          <fieldset className="choice">
            <legend>每秒年數</legend>
            {SPEEDS.map((value) => (
              <label key={value}>
                <input type="radio" name="speed" checked={speed === value} onChange={() => setSpeed(value)} />
                {value}
              </label>
            ))}
          </fieldset>
        </div>
        <Timeline history={history} frame={frame} onSeek={(to) => { pause(); seek(to); }} />
      </section>

      <section className="chronicle">
        <h2>大事</h2>
        {past === 0 && <p className="hint">還沒有大事發生。</p>}
        <ol ref={list} tabIndex={0} aria-label="大事，依年份排列">
          {history.entries.slice(0, past).map((e, i) => (
            <li key={i}>
              <button onClick={() => jump(e)} aria-current={marked === e && e.frame === frame}>
                <span className={`tag ${e.kind}`}>{KINDS[e.kind]}</span>
                <time>{yearLabel(history.years[e.frame]!)}</time>
                <span className="text">{e.text}</span>
                {e.detail && <small>{e.detail}</small>}
              </button>
            </li>
          ))}
        </ol>
      </section>

      <section className="polities">
        <h2>{selected >= 0 ? history.polities[selected]!.name : "各勢力"}</h2>
        {selected >= 0 && (
          <>
            {current ? (
              <Details history={history} standing={current} onSelect={setSelected} />
            ) : (
              <p className="hint">這一年不存在。</p>
            )}
            <button className="link" onClick={() => setSelected(-1)}>取消選取</button>
          </>
        )}
        <div className="scroll">
          <table>
            <thead>
              <tr><th scope="col">勢力</th><th scope="col">地區</th><th scope="col">人口</th><th scope="col">凝聚力</th></tr>
            </thead>
            <tbody>
              {standings.map((s) => (
                <tr key={s.polity} className={s.polity === selected ? "selected" : undefined}>
                  <th scope="row">
                    <button className="link" onClick={() => select(s.polity)} aria-pressed={s.polity === selected}>
                      <Swatch slot={s.slot} />{history.polities[s.polity]!.name}
                    </button>
                  </th>
                  <td>{s.regions}</td>
                  <td>{people(s.population)}</td>
                  <td>{percent(s.cohesion)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
