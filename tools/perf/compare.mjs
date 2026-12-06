// 性能の測り（tools/perf/run.mjs）の判定。Electron 版の test/perf/compare.js の書き起こし。
//   測った値（RUNS 回の中央値）を、この PC の基準値（tools/perf/baseline.json の machines）と比べる。
//   どの項目も、小さいほど良い。基準値より RATIO 倍以上悪く、かつ差が floor より大きければ「劣化」とする。
//   floor: ごく短い時間・少ない量は、PC の混み具合でぶれやすいので、差がこれより小さければ見逃す。
//     この PC（Ryzen 7 9800X3D）で 7 回ずつ 3 組測った揺れ（回ごとの幅）より大きくしている（docs/PERF.md の「性能の基準の関門」）
import os from 'node:os';

export const RATIO = 1.3;

// 時間は、アプリの中の時計で測った「処理の時間 + その後に描いた 1 コマの時間」（vsync を待つ時間を含めない。e2e/mod.rs の timed）。
//   electron: Electron 版の baseline.json の同じ測りの名前。from: その値と並べる jade-rs の値（範囲をそろえた内訳）。
//   scope: Electron 版の値と範囲が違う（並べて出すが、「遅い」とは判定しない）ときの、違いの説明
const NO_PAINT = 'Electron 版の値は画面の中の時計で、処理と配置の計算まで（描く・画面に出すを含まない）。jade-rs は描くまで含む';
export const METRICS = {
  startMs: { label: '起動して一覧が出るまで（前回の大きなメモのタブを戻す）', unit: 'ms', floor: 100, electron: 'startMs', from: 'startUiMs' },
  openMs: { label: '大きなメモを開く', unit: 'ms', floor: 25, electron: 'openMs', scope: NO_PAINT },
  typeMs: {
    label: '大きなメモで 1 文字入力する',
    unit: 'ms',
    floor: 0.5,
    electron: 'typeMs',
    scope: `${NO_PAINT}。画面で測った打鍵から描画までは jade-rs の方が短い（docs/PERF.md の「大きいメモの打鍵」）`,
  },
  focusMs: { label: '編集欄と検索欄の間でフォーカスを動かす', unit: 'ms', floor: 0.5, electron: 'focusMs', scope: NO_PAINT },
  tabMs: { label: 'タブを切り替える（大きなメモとほかのメモ）', unit: 'ms', floor: 2 },
  sidebarMs: { label: 'サイドバーを閉じる・開く', unit: 'ms', floor: 2 },
  searchMs: { label: '一覧を検索する（1 文字打つ。メモ 2000 件）', unit: 'ms', floor: 2 },
  reloadMs: { label: 'フォルダを読み直す（メモ 2000 件）', unit: 'ms', floor: 50 },
  memMB: { label: '大きなメモを開いたアプリ全体のメモリ（起動の直後）', unit: 'MB', floor: 40, electron: 'memMB' },
  mem50MB: { label: 'メモを 50 開いた後のメモリ', unit: 'MB', floor: 40 },
  memImagesMB: { label: '画像と SVG を 20 開いた後のメモリ', unit: 'MB', floor: 60 },
};

// 判定には使わず、原因を探すために出す値
export const DETAILS = {
  firstFrameMs: { label: '起動: main から最初のコマを描くまで', unit: 'ms' },
  // Electron 版の startMs（画面の読み込みの始まりから。main プロセスと窓の生成を含まない）と同じ範囲
  startUiMs: { label: '起動: 窓を作り始めてから一覧が出るまで', unit: 'ms' },
  openHandleMs: { label: '開く: 処理', unit: 'ms' },
  openDrawMs: { label: '開く: 描く（配置の計算を含む）', unit: 'ms' },
  typeHandleMs: { label: '入力 1 回: 処理', unit: 'ms' },
  typeDrawMs: { label: '入力 1 回: 描く', unit: 'ms' },
  typePresentMs: { label: '入力 1 回: 画面に出す（present）', unit: 'ms' },
  typeP95Ms: { label: '入力 1 回: 95 パーセンタイル', unit: 'ms' },
};

// 揺れ: 回ごとの値の幅（最大 − 最小）が、中央値の何倍か。PC が落ち着いていない（熱・裏の処理）と大きくなる。
//   SHAKY を超えた項目は「揺れが大きい」と知らせる（判定は変えない。劣化を見逃さないため）
export const SHAKY = 0.3;

// 中央値（偶数個なら、真ん中の 2 つの平均）
export function median(values) {
  const v = [...values].sort((a, b) => a - b);
  if (!v.length) return NaN;
  const mid = Math.floor(v.length / 2);
  return v.length % 2 ? v[mid] : (v[mid - 1] + v[mid]) / 2;
}

// p パーセンタイル（0〜1。近い順位の値）
export function percentile(values, p) {
  const v = [...values].sort((a, b) => a - b);
  if (!v.length) return NaN;
  return v[Math.min(v.length - 1, Math.max(0, Math.ceil(p * v.length) - 1))];
}

export function spread(values) {
  const v = values.filter((x) => typeof x === 'number' && Number.isFinite(x));
  if (v.length < 2) return 0;
  const m = median(v);
  return m > 0 ? (Math.max(...v) - Math.min(...v)) / m : 0;
}

// base・current: { 項目: 値 }。戻り値: 項目ごとの { key, label, unit, base, value, ratio, regressed, isNew }
export function compare(base, current) {
  return Object.entries(METRICS).map(([key, m]) => {
    const value = current[key];
    const b = base?.[key];
    if (typeof b !== 'number') return { key, ...m, base: null, value, ratio: null, regressed: false, isNew: true };
    const ratio = value / b;
    return { key, ...m, base: b, value, ratio, regressed: value > b * RATIO && value - b > m.floor, isNew: false };
  });
}

// PC の名前（Electron 版の test/machine.js と同じ作り方。Electron 版の基準値と同じ PC を並べるため）
export function machineKey(cpu = os.cpus()[0]?.model) {
  const key = String(cpu ?? '')
    .replace(/\((R|TM)\)/gi, '')
    .replace(/[^A-Za-z0-9.]+/g, '-')
    .replace(/^-+|-+$/g, '');
  return key || 'unknown';
}

export function machineInfo() {
  return { cpu: os.cpus()[0]?.model?.trim(), cores: os.cpus().length, memoryGB: Math.round(os.totalmem() / 2 ** 30) };
}

// その PC の基準値（無ければ null）
export function baselineFor(data, cpu) {
  return data?.machines?.[machineKey(cpu)] ?? null;
}

export const NOTE =
  '性能の測り（node tools/perf/run.mjs）の基準値。PC ごとに持つ（machines の名前は CPU 名から作る。Electron 版の test/machine.js と同じ）。基準値は、PC が空いているときに --write-baseline で書く（無い PC では測らずに止める）';

// その PC の基準値を書き足した、新しい baseline.json の中身（ほかの PC の基準値は残す）
export function putBaseline(data, cpu, entry) {
  return { note: NOTE, machines: { ...(data?.machines ?? {}), [machineKey(cpu)]: entry } };
}

// 基準値に無い項目だけを、測った値で書き足す（ある項目は変えない。--add-new）
export function addMissing(baseMetrics, current) {
  const metrics = { ...baseMetrics };
  const added = [];
  for (const key of Object.keys(METRICS)) {
    if (typeof metrics[key] === 'number' || typeof current[key] !== 'number') continue;
    metrics[key] = Math.round(current[key] * 100) / 100;
    added.push(key);
  }
  return { metrics, added };
}

// Electron 版の基準値（同じ PC）と並べる。範囲が同じ項目で、jade-rs の方が RATIO 倍以上悪く、差が floor を超えたものは worse。
//   current: jade-rs の値（判定の項目と内訳）。electron: Electron 版の baseline.json の、その PC の metrics（無ければ null）
export function compareElectron(current, electron) {
  return Object.entries(METRICS)
    .filter(([, m]) => m.electron)
    .map(([key, m]) => {
      const e = electron?.[m.electron];
      const value = current[m.from ?? key];
      const row = { key, label: m.label, unit: m.unit, scope: m.scope ?? null, electron: null, value, ratio: null, worse: false };
      if (typeof e !== 'number' || typeof value !== 'number') return row;
      const ratio = value / e;
      return { ...row, electron: e, ratio, worse: !m.scope && value > e * RATIO && value - e > m.floor };
    });
}
