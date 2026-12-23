# 工作規則
- 先讀 SPEC.md、docs/MODEL.md 和 docs/DECISIONS.md。
- 一次只做一個 T 編號，完成後跑全部測試：`./check.sh`。
- sim-core 禁止浮點數、系統時間、檔案、網路和未固定順序的集合。
- sim-core 禁止出現特定國家、人物或歷史事件的判斷。
- 不得編造史料、數值或文獻。假設必須標為 assumed。
- 不得為了讓結果更像真實歷史而私下調參數；調整須記入 CALIBRATION.md。
- 成品不得呼叫任何 AI 或 LLM 服務。
- 改變模擬結果的修改必須提升模型版本（`sim-core/src/lib.rs` 的 `MODEL_VERSION`），再用 `./check.sh --bless` 更新基準雜湊。
