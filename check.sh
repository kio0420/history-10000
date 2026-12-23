#!/usr/bin/env bash
# 跑完所有檢查。--bless：模型版本提升後，更新基準雜湊。
# 互不相依的檢查會同時執行；任何一項失敗，整體就失敗。
set -euo pipefail
cd "$(dirname "$0")"

logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
names=() pids=()

# 在背景執行一項檢查：spawn <名稱> <指令…>
spawn() {
  local name=$1
  shift
  "$@" >"$logs/$name" 2>&1 &
  names+=("$name") pids+=($!)
}

# 等待所有背景檢查；失敗的印出完整輸出
finish() {
  local failed=0 i
  for i in "${!pids[@]}"; do
    if wait "${pids[$i]}"; then
      echo "通過  ${names[$i]}"
    else
      echo "失敗  ${names[$i]}"
      cat "$logs/${names[$i]}"
      failed=1
    fi
  done
  names=() pids=()
  return $failed
}

rust_checks() {
  cargo clippy --locked --workspace --all-targets -- -D warnings
  cargo test --locked --workspace
}

web() {
  cd apps/web
  npm ci --no-audit --no-fund
  npm run build
}

python3 pipeline/make_toy_world.py
python3 pipeline/bake.py
python3 pipeline/make_trial_world.py out/trial.bin

spawn 核心規則 python3 pipeline/check_core.py
spawn 地區資料 python3 pipeline/check_regions.py
spawn 格式 cargo fmt --check
spawn 原生建置 cargo build --locked --release -p sim-cli
spawn WASM建置 cargo build --locked --release -p sim-wasm --target wasm32-unknown-unknown
finish

if [[ "${1:-}" == "--bless" ]]; then
  ./target/release/sim-cli hashes --seed 1 >data/golden/toy-seed-1.csv
fi

spawn Rust檢查與測試 rust_checks
spawn 原生與WASM比對 node pipeline/compare_wasm.mjs
spawn 真實地圖原生與WASM比對 node pipeline/compare_wasm.mjs --world out/trial.bin 1 2
spawn 前端 web
finish
