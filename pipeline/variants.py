"""用不同參數各跑一批世界並排比較，例如關閉某個機制看它有沒有作用。

用法：python pipeline/variants.py <名稱>:<參數>=<值>[,<參數>=<值>…] …
沒有改動的「基準」一定會列在第一欄。環境變數 WORLDS 可改世界數，預設 200。
"""

import os
import subprocess
import sys
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor
from decimal import Decimal
from pathlib import Path

from bake import ROOT, bake_params


def load(changes):
    params = tomllib.loads((ROOT / "data/params.toml").read_text(encoding="utf-8"), parse_float=Decimal)
    for change in filter(None, changes.split(",")):
        name, value = change.split("=")
        value = Decimal(value)
        # 對照實驗可以超出合理範圍，例如設為 0
        params[name] |= {"value": value, "min": value, "max": value}
    return bake_params(params)


def survey(job):
    changes, path = job
    path.write_bytes(load(changes))
    out = subprocess.run(
        [ROOT / "target/release/sim-cli", "survey", "--params", path, "--worlds", os.environ.get("WORLDS", "200")],
        cwd=ROOT, check=True, capture_output=True, text=True).stdout
    return [line.rsplit(",", 1) for line in out.splitlines()]


def main():
    variants = [("基準", "")] + [tuple(a.split(":", 1)) for a in sys.argv[1:]]
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(os.cpu_count()) as pool:
        jobs = [(changes, Path(folder) / f"{i}.bin") for i, (_, changes) in enumerate(variants)]
        columns = list(pool.map(survey, jobs))
    print("| | " + " | ".join(name for name, _ in variants) + " |")
    print("|---" * (len(variants) + 1) + "|")
    for row in zip(*columns):
        print(f"| {row[0][0]} | " + " | ".join(value for _, value in row) + " |")


if __name__ == "__main__":
    main()
