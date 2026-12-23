"""把真實地區配上虛構勢力，只用來測試核心與量測效能，不代表任何史實。

用法：python pipeline/make_trial_world.py 輸出檔.bin [勢力數]
"""

import json
import sys
from pathlib import Path

from bake import bake_world

ROOT = Path(__file__).resolve().parent.parent


def main(target, count):
    data = json.loads((ROOT / "data/regions/regions.json").read_text(encoding="utf-8"))
    regions = data["regions"]
    near = {r["id"]: [] for r in regions}
    edges = []
    for a, b, cost, kind in data["edges"]:
        edges += [{"from": a, "to": b, "cost": cost, "kind": kind}, {"from": b, "to": a, "cost": cost, "kind": kind}]
        near[a].append(b)
        near[b].append(a)
    for r in regions:
        r["controller"] = None
    polities, taken = [], set()
    # 從人口最多的地區起設立首都，並避開已有勢力的鄰近地區
    for home in sorted(regions, key=lambda r: (-r["population"], r["id"])):
        land = {home["id"], *near[home["id"]]}
        if len(polities) == count:
            break
        if land & taken:
            continue
        taken |= land
        key = len(polities) + 1
        for i in land:
            regions[i - 1]["controller"] = key
        polities.append({
            "key": key, "capital": home["id"], "government": "kingdom", "subsistence": "farming",
            "cohesion": "0.6", "legitimacy": "0.6", "admin_capacity": "2.0", "military_org": "1.0",
            "ruler_skill": "0.5", "treasury": 0,
        })
    world = {"start_year": -500, "zones": data["zones"], "regions": regions, "edges": edges, "polities": polities}
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(bake_world(world))
    print(f"{len(regions)} 地區、{len(polities)} 個虛構勢力")


if __name__ == "__main__":
    main(Path(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 60)
