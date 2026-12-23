"""檢查 sim-core 是否違反規格 3.1 與 3.2：國名、人名、浮點數、不允許的相依。

用法：python pipeline/check_core.py
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORE = ROOT / "crates/sim-core"
FLOAT = re.compile(r"\bf(?:16|32|64|128)\b|(?<![\w.])\d[\d_]*(?:\.\d[\d_]*|[eE][+-]?\d+)(?!\w*\.)|\d_?f(?:32|64)\b")


def name_pattern(names):
    latin = [re.escape(n) for n in names if n.isascii()]
    other = [re.escape(n) for n in names if not n.isascii()]
    # 底線與大小寫交界也算斷字，才能抓到 is_rome 與 RomeBonus
    parts = [rf"(?<![a-zA-Z])(?i:{'|'.join(latin)})(?![a-z])",
             rf"(?<=[a-z])(?:{'|'.join(n[:1].upper() + n[1:] for n in latin)})(?![a-z])"]
    return re.compile("|".join(parts + other))


def load_names():
    lines = (ROOT / "pipeline/forbidden_names.txt").read_text(encoding="utf-8").splitlines()
    names = {n.strip() for n in lines if n.strip() and not n.startswith("#")}
    for path in (ROOT / "data/polities").glob("*.yaml"):
        for zh, en in re.findall(r"display_name:\s*\{\s*zh:\s*([^,}]+?)\s*,\s*en:\s*([^,}]+?)\s*\}",
                                 path.read_text(encoding="utf-8")):
            names |= {zh, en}
    return sorted(names)


def problems(text, names):
    found = []
    for number, line in enumerate(text.splitlines(), 1):
        if m := names.search(line):
            found.append((number, f"出現國名或人名「{m[0]}」"))
        # 註解可以寫小數，程式碼不行
        if m := FLOAT.search(line.split("//")[0]):
            found.append((number, f"出現浮點數「{m[0]}」"))
    return found


def self_test(names):
    """確認掃描器真的會抓，避免規則失效卻一直顯示通過。"""
    for bad in ('if p == "Rome"', "fn is_rome()", "RomeBonus", "let isRome = 1;", "// 秦", "let x: f64;",
                "x * 0.5", "1e3", "2f32"):
        assert problems(bad, names), f"應該抓到：{bad}"
    for good in ("let chromed = 1;", "self.0", "0..10", "t.0.raw()", "0xE169", "// 約 0.5", "1..=3"):
        assert not problems(good, names), f"不該抓到：{good}"


def main():
    names = name_pattern(load_names())
    self_test(names)
    failed = False
    for path in sorted([*CORE.rglob("*.rs"), CORE / "Cargo.toml"]):
        # 版本號看起來像小數，所以 Cargo.toml 只查相依
        if path.name == "Cargo.toml":
            hits = [(1, "sim-core 不得有相依套件")] if "dependencies" in path.read_text() else []
        else:
            hits = problems(path.read_text(encoding="utf-8"), names)
        for number, message in hits:
            failed = True
            print(f"{path.relative_to(ROOT)}:{number}: {message}")
    if "#![no_std]" not in (CORE / "src/lib.rs").read_text(encoding="utf-8"):
        failed = True
        print("sim-core 必須是 no_std")
    sys.exit(failed)


if __name__ == "__main__":
    main()
