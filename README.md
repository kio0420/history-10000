# 歷史重跑一萬次

從公元前 500 年的地形與勢力出發，讓世界自己發展一萬次。完整規格見 [SPEC.md](SPEC.md)。

**目前進度**：T01、T03、T04、T05、T06（M1 完成）。可以在瀏覽器播放一個世界，但只有 100 個地區的虛構世界，沒有真實歷史資料，任何結果都不代表歷史。

## 執行

需要 Rust（版本由 `rust-toolchain.toml` 指定）、Python 3.11 以上與 Node.js 22。

```bash
./check.sh
```

這會跑完所有測試並建置網頁。之後可以在瀏覽器播放世界，網址 `#/world/{模型版本}/{種子}` 可以分享：

```bash
npm --prefix apps/web run dev
```

印出一個世界的重大事件：

```bash
./target/release/sim-cli history --seed 1
```

量測單一世界耗時：

```bash
./target/release/sim-cli bench
```

## 文件

- [資料來源與授權](docs/DATA_SOURCES.md)
- [地區怎麼產生](docs/REGIONS.md)
- [設計決策](docs/DECISIONS.md)
- [模型](docs/MODEL.md)
- [各機制的對照實驗](experiments/t05-ablation.md)
- [校準紀錄](docs/CALIBRATION.md)
