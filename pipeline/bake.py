"""將 world.json 與 params.toml 轉成模擬核心讀取的位元組，格式見 sim-core 的 world.rs 與 params.rs。

用法：python pipeline/bake.py [world.json world.bin]
"""

import json
import struct
import sys
import tomllib
from decimal import ROUND_FLOOR, Decimal
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NONE = 0xFFFFFFFF
TERRAIN = ["plain", "hills", "mountain", "steppe", "desert"]
EDGE = ["land", "river", "sea"]
GOVERNMENT = ["city_state", "kingdom", "empire", "tribal_league"]
SUBSISTENCE = ["farming", "nomadic", "mixed"]


def fixed(value):
    """十進位小數轉成 20 個小數位的定點數，向負無限大取整。"""
    if isinstance(value, float):
        raise TypeError("小數必須以字串或 Decimal 傳入，不可經過浮點數")
    return int((Decimal(value) * (1 << 20)).to_integral_value(ROUND_FLOOR))


def bake_world(world):
    regions = sorted(world["regions"], key=lambda r: r["id"])
    polities = sorted(world["polities"], key=lambda p: p["key"])
    index = {r["id"]: i for i, r in enumerate(regions)}
    out = bytearray(b"H10KWLD\x01")
    out += struct.pack("<iIIII", world["start_year"], world["zones"],
                       len(regions), len(world["edges"]), len(polities))
    for r in regions:
        controller = NONE if r["controller"] is None else r["controller"]
        out += struct.pack(
            "<IiiBBBHiIIqHqI", r["id"], r["x"], r["y"], TERRAIN.index(r["terrain"]),
            r["coast"], r["river"], r["zone"], r["elevation"], r["base_land"], r["population"],
            fixed(r["agriculture"]), r["identity"], fixed(r["loyalty"]), controller)
    for e in sorted(world["edges"], key=lambda e: (index[e["from"]], index[e["to"]])):
        out += struct.pack("<IIIB", index[e["from"]], index[e["to"]], e["cost"], EDGE.index(e["kind"]))
    for p in polities:
        out += struct.pack(
            "<IIBBqqqqqq", p["key"], index[p["capital"]], GOVERNMENT.index(p["government"]),
            SUBSISTENCE.index(p["subsistence"]), fixed(p["cohesion"]), fixed(p["legitimacy"]),
            fixed(p["admin_capacity"]), fixed(p["military_org"]), fixed(p["ruler_skill"]),
            p["treasury"])
    return bytes(out)


def bake_params(params):
    out = bytearray(b"H10KPAR\x01" + struct.pack("<I", len(params)))
    for name, p in params.items():
        if not p["min"] <= p["value"] <= p["max"]:
            raise ValueError(f"{name} 超出合理範圍 {p['min']}–{p['max']}")
        if not p["about"].strip():
            raise ValueError(f"{name} 缺少說明")
        out += struct.pack("<B", len(name)) + name.encode("ascii") + struct.pack("<q", fixed(p["value"]))
    return bytes(out)


def main(source, target):
    world = json.loads(source.read_text(encoding="utf-8"), parse_float=Decimal)
    target.write_bytes(bake_world(world))


if __name__ == "__main__":
    if len(sys.argv) == 3:
        main(Path(sys.argv[1]), Path(sys.argv[2]))
    else:
        main(ROOT / "data/toy/world.json", ROOT / "data/toy/world.bin")
        text = (ROOT / "data/params.toml").read_text(encoding="utf-8")
        baked = bake_params(tomllib.loads(text, parse_float=Decimal))
        (ROOT / "data/params.bin").write_bytes(baked)
