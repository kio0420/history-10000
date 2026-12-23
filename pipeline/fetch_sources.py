#!/usr/bin/env python3
"""依 data/sources/sources.json 下載原始資料到 data/raw/（不進 git），並核對大小與 SHA-256。

用法：
  python3 pipeline/fetch_sources.py              下載全部
  python3 pipeline/fetch_sources.py ID [ID ...]  只下載指定來源
  python3 pipeline/fetch_sources.py --list       只列出，不下載
  python3 pipeline/fetch_sources.py --lock       把實際的大小與雜湊寫回清單（換版本時才用）
"""

import argparse
import concurrent.futures
import hashlib
import json
import pathlib
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "data/sources/sources.json"
RAW = ROOT / "data/raw"


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def matches(path, entry):
    return path.stat().st_size == entry["bytes"] and digest(path) == entry["sha256"]


def fetch(source_id, entry, lock):
    """回傳錯誤訊息；成功時回傳 None。"""
    path = RAW / source_id / entry["file"]
    if not (path.exists() and (lock or matches(path, entry))):
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_name(path.name + ".part")
        request = urllib.request.Request(entry["url"], headers={"User-Agent": "data-fetch/1.0"})
        try:
            with urllib.request.urlopen(request, timeout=60) as response, part.open("wb") as out:
                while chunk := response.read(1 << 20):
                    out.write(chunk)
        except OSError as error:
            return f"{source_id}/{entry['file']}：下載失敗：{error}"
        if not lock and not matches(part, entry):
            return f"{source_id}/{entry['file']}：大小或雜湊與清單不符，檔案留在 {part}"
        part.replace(path)
    if lock:
        entry["bytes"], entry["sha256"] = path.stat().st_size, digest(path)
    print(f"完成 {source_id}/{entry['file']}", flush=True)
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("ids", nargs="*")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--lock", action="store_true")
    args = parser.parse_args()

    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    sources = {s["id"]: s for s in manifest["sources"]}
    if unknown := set(args.ids) - set(sources):
        sys.exit(f"清單裡沒有：{'、'.join(sorted(unknown))}")
    chosen = [sources[i] for i in args.ids] or list(sources.values())

    if args.list:
        for s in chosen:
            size = sum(f["bytes"] for f in s["files"]) / 1e6
            print(f"{s['id']}\t{s['licence']}\t{size:.1f} MB\t{s['title']}")
        return

    jobs = [(s["id"], f) for s in chosen for f in s["files"]]
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        errors = [e for e in pool.map(lambda job: fetch(*job, args.lock), jobs) if e]
    if args.lock:
        text = json.dumps(manifest, ensure_ascii=False, indent=2) + "\n"
        MANIFEST.write_text(text, encoding="utf-8")
    if errors:
        sys.exit("\n".join(errors))


if __name__ == "__main__":
    main()
