export type Request = { seed: string; base: string };

export type Result = {
  ok: true;
  seed: string;
  years: number;
  milliseconds: number;
  /** 最後一年的狀態雜湊 */
  hash: string;
  /** 與原生版相同的年數；只有種子 1 附有原生版紀錄，其他種子為 null */
  matched: number | null;
};

export type Reply = Result | { ok: false; message: string };
