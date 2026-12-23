import { type FormEvent, StrictMode, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import type { Reply, Request } from "./protocol";
import "./style.css";

const MAX_SEED = 2n ** 64n - 1n;

function validSeed(text: string) {
  return /^\d{1,20}$/.test(text) && BigInt(text) <= MAX_SEED;
}

function App() {
  const [seed, setSeed] = useState("1");
  const [running, setRunning] = useState(false);
  const [reply, setReply] = useState<Reply>();
  const worker = useRef<Worker>(undefined);

  useEffect(() => {
    const w = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    w.onmessage = ({ data }: MessageEvent<Reply>) => {
      setReply(data);
      setRunning(false);
    };
    w.onerror = () => {
      setReply({ ok: false, message: "模擬程式無法啟動" });
      setRunning(false);
    };
    worker.current = w;
    return () => w.terminate();
  }, []);

  const run = (event: FormEvent) => {
    event.preventDefault();
    setRunning(true);
    const request: Request = { seed, base: new URL(".", document.baseURI).href };
    worker.current?.postMessage(request);
  };

  return (
    <main>
      <h1>歷史重跑一萬次</h1>
      <p>
        目前是 100 個地區的虛構世界，用來確認瀏覽器與桌機算出同一段歷史。地圖播放尚未製作。
      </p>
      <form onSubmit={run}>
        <label htmlFor="seed">種子</label>
        <input
          id="seed"
          inputMode="numeric"
          value={seed}
          onChange={(e) => setSeed(e.target.value.trim())}
          aria-invalid={!validSeed(seed)}
          aria-describedby="seed-help"
        />
        <button disabled={running || !validSeed(seed)}>{running ? "計算中…" : "跑 1,000 年"}</button>
        <small id="seed-help">0 到 {MAX_SEED.toString()} 的整數。種子 1 附有桌機版紀錄可比對。</small>
      </form>
      <section aria-live="polite">
        {reply && !reply.ok && <p className="bad">{reply.message}</p>}
        {reply?.ok && (
          <dl>
            <dt>種子</dt>
            <dd>{reply.seed}</dd>
            <dt>公元 500 年的狀態雜湊</dt>
            <dd>
              <code>{reply.hash}</code>
            </dd>
            <dt>耗時</dt>
            <dd>{reply.milliseconds.toFixed(1)} 毫秒</dd>
            {reply.matched !== null && (
              <>
                <dt>與桌機版比對</dt>
                <dd className={reply.matched === reply.years ? "good" : "bad"}>
                  {reply.matched} / {reply.years} 年相同
                </dd>
              </>
            )}
          </dl>
        )}
      </section>
    </main>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
