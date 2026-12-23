"""產生玩具世界 world.json。全部虛構，只用整數運算，所以每台電腦的結果相同。

用法：python pipeline/make_toy_world.py [輸出檔] [欄數 列數 勢力數]
"""

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CELL = 1000
MASK = (1 << 64) - 1
NAMES = [("甲", "Alder"), ("乙", "Birch"), ("丙", "Cedar"), ("丁", "Doum"), ("戊", "Elm")]
# 地形：每區土地承載量、移動成本
TERRAIN = {
    "plain": (400_000, 100),
    "hills": (180_000, 160),
    "mountain": (50_000, 320),
    "steppe": (40_000, 90),
    "desert": (12_000, 240),
}


def roll(limit, *key):
    """與呼叫順序無關的整數亂數，介於 0 與 limit-1。"""
    h = 0x243F6A8885A308D3
    for k in key:
        h = ((h ^ k) + 0x9E3779B97F4A7C15) & MASK
        h = ((h ^ (h >> 30)) * 0xBF58476D1CE4E5B9) & MASK
        h = ((h ^ (h >> 27)) * 0x94D049BB133111EB) & MASK
        h ^= h >> 31
    return h % limit


def terrain_at(col, row, cols, rows):
    if row * 5 < rows:
        return "steppe"
    # 一道南北向山脈，中間留兩個隘口
    if col == cols // 2 and row % 4 != 2:
        return "mountain"
    r = roll(100, 1, col, row)
    if row * 5 >= rows * 4 and r < 45:
        return "desert"
    return "plain" if r < 60 else "hills"


def make(cols, rows, polity_count):
    regions = []
    river_col = cols // 4
    for row in range(rows):
        for col in range(cols):
            terrain = terrain_at(col, row, cols, rows)
            land = TERRAIN[terrain][0] * (75 + roll(51, 2, col, row)) // 100
            river = col == river_col
            if river:
                land = land * 3 // 2
            regions.append({
                "id": row * cols + col + 1,
                "x": col * CELL + (row % 2) * CELL // 2 + roll(301, 3, col, row) - 150,
                "y": row * CELL + roll(301, 4, col, row) - 150,
                "terrain": terrain,
                "coast": col in (0, cols - 1) or row == rows - 1,
                "river": river,
                "zone": min(row * 4 // rows, 3),
                "elevation": {"mountain": 2500, "hills": 600, "steppe": 900}.get(terrain, 150)
                + roll(200, 5, col, row),
                "base_land": land,
                "population": land * (30 + roll(41, 6, col, row)) // 100,
                "agriculture": "0.8" if terrain == "steppe" else "1.0",
                "identity": (row * 2 // rows) * 3 + min(col * 3 // cols, 2),
                "loyalty": "0.5",
                "controller": None,
            })

    edges = []
    for row in range(rows):
        for col in range(cols):
            here = regions[row * cols + col]
            # 交錯排列的格子，每格有六個鄰居；這裡只列向東與向下的，反向另補
            shift = row % 2
            for dc, dr in ((1, 0), (shift - 1, 1), (shift, 1)):
                c, r = col + dc, row + dr
                if not (0 <= c < cols and 0 <= r < rows):
                    continue
                there = regions[r * cols + c]
                kind = "river" if here["river"] and there["river"] else "land"
                cost = (TERRAIN[here["terrain"]][1] + TERRAIN[there["terrain"]][1]) // 2
                edges.append((here["id"], there["id"], cost // 2 if kind == "river" else cost, kind))
    # 沿南岸的一條遠程海路
    south = (rows - 1) * cols
    edges.append((regions[south]["id"], regions[south + cols - 1]["id"], 150, "sea"))
    edges = sorted(edges + [(b, a, cost, kind) for a, b, cost, kind in edges])

    neighbors = {}
    for a, b, _, _ in edges:
        neighbors.setdefault(a, []).append(b)
    polities = []
    for i in range(polity_count):
        nomadic = i == 0
        # 首都分散在地圖上，避開已被占用的地區
        want = "steppe" if nomadic else "plain"
        capital = min(
            (r for r in regions if r["terrain"] == want and r["controller"] is None),
            key=lambda r: (
                -min((abs(r["x"] - regions[p["capital"] - 1]["x"])
                      + abs(r["y"] - regions[p["capital"] - 1]["y"]) for p in polities), default=0),
                r["id"],
            ),
        )
        zh, en = NAMES[i] if i < len(NAMES) else (f"勢力{i + 1}", f"Polity {i + 1}")
        key = i + 1
        for rid in [capital["id"], *neighbors[capital["id"]][: 3 + i % 3]]:
            if regions[rid - 1]["controller"] is None:
                regions[rid - 1]["controller"] = key
        polities.append({
            "key": key,
            "display_name": {"zh": zh, "en": en},
            "capital": capital["id"],
            "government": "tribal_league" if nomadic else ("city_state" if i % 3 == 2 else "kingdom"),
            "subsistence": "nomadic" if nomadic else "farming",
            "cohesion": f"0.{45 + roll(30, 7, i)}",
            "legitimacy": f"0.{45 + roll(30, 8, i)}",
            "admin_capacity": f"{1 + roll(3, 9, i)}.0",
            "military_org": "1.0",
            "ruler_skill": "0.5",
            "treasury": 0,
            "confidence": "assumed",
            "source": None,
            "notes": "虛構勢力",
        })
    return {
        "name": "玩具世界",
        "start_year": -500,
        "zones": 4,
        "regions": regions,
        "edges": [{"from": a, "to": b, "cost": c, "kind": k} for a, b, c, k in edges],
        "polities": polities,
    }


def dump(world):
    """每筆資料一行，方便比對差異。"""
    parts = []
    for name, value in world.items():
        if isinstance(value, list):
            rows = ",\n".join("  " + json.dumps(v, ensure_ascii=False) for v in value)
            text = f"[\n{rows}\n]"
        else:
            text = json.dumps(value, ensure_ascii=False)
        parts.append(f"{json.dumps(name)}: {text}")
    return "{\n" + ",\n".join(parts) + "\n}\n"


if __name__ == "__main__":
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "data/toy/world.json"
    size = [int(a) for a in sys.argv[2:5]] or [10, 10, 5]
    out.write_text(dump(make(*size)), encoding="utf-8")
