import { type FormEvent, StrictMode, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Player } from "./Player";
import type { Reply, Request } from "./protocol";
import "./style.css";

const MAX_SEED = 2n ** 64n - 1n;

function validSeed(text: string) {
  return /^\d{1,20}$/.test(text) && BigInt(text) <= MAX_SEED;
}

/** 網址格式：`#/world/{模型版本}/{種子}` */
function readAddress() {
  const [, version, seed = ""] = /^#\/world\/([\w.]+)\/(\d+)$/.exec(location.hash) ?? [];
  return validSeed(seed) ? { version, seed: BigInt(seed).toString() } : { version: undefined, seed: "1" };
}

function App() {
  const [address, setAddress] = useState(readAddress);
  const [draft, setDraft] = useState(address.seed);
  const [reply, setReply] = useState<Reply>();
  const worker = useRef<Worker>(undefined);
  const wanted = useRef(address.seed);

  useEffect(() => {
    const w = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    w.onmessage = ({ data }: MessageEvent<Reply>) => {
      // 連續換種子時，忽略較早那次的結果
      const seed = data.ok ? data.history.seed : data.seed;
      if (seed === wanted.current) setReply(data);
    };
    w.onerror = () => setReply({ ok: false, seed: wanted.current, message: "模擬程式無法啟動" });
    worker.current = w;
    const follow = () => setAddress(readAddress());
    addEventListener("hashchange", follow);
    return () => {
      w.terminate();
      removeEventListener("hashchange", follow);
    };
  }, []);

  useEffect(() => {
    wanted.current = address.seed;
    setDraft(address.seed);
    const request: Request = { seed: address.seed, base: new URL(".", document.baseURI).href };
    worker.current?.postMessage(request);
  }, [address.seed]);

  const history = reply?.ok ? reply.history : undefined;
  const fresh = history?.seed === address.seed;
  const version = history?.version;
  // 沒有指定版本時補上，使用者複製的網址才完整
  useEffect(() => {
    if (fresh && (!address.version || address.version === "latest")) {
      window.history.replaceState(null, "", `#/world/${version}/${address.seed}`);
    }
  }, [fresh, version, address]);

  const open = (seed: string) => {
    location.hash = `#/world/${version ?? "latest"}/${BigInt(seed)}`;
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    open(draft);
  };
  const random = () => open(crypto.getRandomValues(new Uint32Array(1))[0]!.toString());
  const outdated = fresh && address.version && address.version !== "latest" && address.version !== version;

  return (
    <>
      <header>
        <h1>歷史重跑一萬次</h1>
        <form onSubmit={submit}>
          <label htmlFor="seed">種子</label>
          <input
            id="seed"
            inputMode="numeric"
            value={draft}
            onChange={(e) => setDraft(e.target.value.trim())}
            aria-invalid={!validSeed(draft)}
          />
          <button disabled={!validSeed(draft)}>開啟世界</button>
          <button type="button" onClick={random}>隨機</button>
        </form>
        <p className="notice">虛構世界，模型未校準，不代表真實歷史。</p>
        {!validSeed(draft) && <p className="bad" role="alert">種子須是 0 到 {MAX_SEED.toString()} 的整數。</p>}
        {outdated && (
          <p className="bad" role="status">
            這個網址來自模型 {address.version}，目前使用 {version}，所以看到的歷史與當時不同。
          </p>
        )}
      </header>
      <main>
        {reply && !reply.ok && <p className="bad" role="alert">{reply.message}</p>}
        {!reply && <p className="hint" role="status">正在計算 1,000 年的歷史…</p>}
        {history && <Player key={history.seed} history={history} />}
      </main>
      {history && (
        <footer>
          模型 {history.version}．種子 {history.seed}．1,000 年算了 {history.milliseconds.toFixed(0)} 毫秒．最後一年的雜湊{" "}
          <code>{history.hash}</code>
          {history.matched !== null && `．與桌機版比對：${history.matched} / 1000 年相同`}
        </footer>
      )}
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
