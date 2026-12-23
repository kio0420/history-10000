"""檢查 data/regions/ 的地區、路線與外框是否一致。用法：python pipeline/check_regions.py"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TERRAIN = {"plain", "hills", "mountain", "steppe", "desert"}


def problems(world, shapes):
    regions, edges = world["regions"], world["edges"]
    ids = [r["id"] for r in regions]
    if ids != list(range(1, len(ids) + 1)):
        yield "地區 id 必須從 1 起連續遞增"
    if not 2700 <= len(ids) <= 3300:
        yield f"地區數 {len(ids)} 偏離規格的約 3,000"
    for r in regions:
        if not 0 <= r["population_low"] <= r["population"] <= r["population_high"]:
            yield f"地區 {r['id']} 的起始人口不在 HYDE 兩格之間"
        if r["population"] > r["base_land"] or r["base_land"] <= 0:
            yield f"地區 {r['id']} 的承載量不足以養活起始人口"
        if r["terrain"] not in TERRAIN or not 0 <= r["zone"] < world["zones"] or r["area_km2"] <= 0:
            yield f"地區 {r['id']} 的屬性不正確"

    near = {i: [] for i in ids}
    pairs = [(a, b) for a, b, _, _ in edges]
    if pairs != sorted(set(pairs)):
        yield "路線必須排序且不重複"
    for a, b, cost, kind in edges:
        if not (a < b and a in near and b in near and cost > 0 and kind in ("land", "river", "sea")):
            yield f"路線 {a}–{b} 不正確"
            return
        near[a].append(b)
        near[b].append(a)
    seen, todo = {1}, [1]
    while todo:
        for j in near[todo.pop()]:
            if j not in seen:
                seen.add(j)
                todo.append(j)
    if len(seen) != len(ids):
        yield f"有 {len(ids) - len(seen)} 個地區走不到"

    outlines = [g["id"] for g in shapes["objects"]["data"]["geometries"]]
    if sorted(outlines) != ids:
        yield "外框與地區不是一對一"


def read(name):
    return json.loads((ROOT / "data/regions" / name).read_text(encoding="utf-8"))


if __name__ == "__main__":
    found = list(problems(read("regions.json"), read("shapes.json")))
    print("\n".join(found[:20]) or "地區資料一致")
    raise SystemExit(bool(found))
