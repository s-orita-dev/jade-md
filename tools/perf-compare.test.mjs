// 性能の測りの判定（tools/perf/compare.mjs）のテスト。Electron 版の test/unit/perfcompare.test.js の書き起こし
//   （形・テーマごとの比べ（--variants）は写していないので、その 2 件は除く）と、jade-rs で足した物（Electron 版との並べ・混み具合）
import test from 'node:test';
import assert from 'node:assert/strict';
import os from 'node:os';
import { median, percentile, compare, compareElectron, RATIO, METRICS, spread, SHAKY, addMissing, baselineFor, putBaseline, machineKey } from './perf/compare.mjs';
import { busyReason } from './perf/run.mjs';

test('中央値: 奇数個は真ん中、偶数個は真ん中の 2 つの平均。並び順によらない', () => {
  assert.equal(median([5, 1, 3]), 3);
  assert.equal(median([4, 1, 3, 2]), 2.5);
  assert.ok(Number.isNaN(median([])));
});

const base = { startMs: 2000, openMs: 300, typeMs: 4, focusMs: 1, tabMs: 10, sidebarMs: 10, searchMs: 10, reloadMs: 200, memMB: 200, mem50MB: 300, memImagesMB: 400 };
const regressed = (rows) => rows.filter((r) => r.regressed).map((r) => r.key);

test('基準値と同じくらいなら、劣化としない', () => {
  assert.deepEqual(regressed(compare(base, { ...base, startMs: 2100, openMs: 310, typeMs: 4.2, memMB: 220 })), []);
});

test(`基準値より ${RATIO} 倍以上悪く、差も大きければ劣化とする`, () => {
  const worse = Object.fromEntries(Object.entries(base).map(([k, v]) => [k, v * 2]));
  assert.deepEqual(regressed(compare(base, worse)), Object.keys(METRICS));
});

test('倍率が大きくても、差がごく小さければ見逃す（PC の混み具合によるぶれ）', () => {
  // 入力 1ms → 1.4ms は 1.4 倍だが、差は 0.4ms（下限 0.5ms より小さい）
  assert.deepEqual(regressed(compare({ ...base, typeMs: 1 }, { ...base, typeMs: 1.4 })), []);
  assert.equal(METRICS.typeMs.floor > 0.4, true);
  // メモリは 1.35 倍だが差 35MB（下限 40MB より小さい）
  assert.deepEqual(regressed(compare({ ...base, memMB: 100 }, { ...base, memMB: 135 })), []);
  assert.deepEqual(regressed(compare({ ...base, memMB: 100 }, { ...base, memMB: 150 })), ['memMB']);
});

test('良くなったぶんは劣化としない', () => {
  const better = Object.fromEntries(Object.entries(base).map(([k, v]) => [k, v / 2]));
  assert.deepEqual(regressed(compare(base, better)), []);
});

test('基準値に無い項目は、新しい項目として扱い、劣化としない', () => {
  const rows = compare({ startMs: 2000 }, { ...base, openMs: 999, typeMs: 99 });
  assert.deepEqual(regressed(rows), []);
  assert.deepEqual(
    rows.filter((r) => r.isNew).map((r) => r.key),
    Object.keys(METRICS).filter((k) => k !== 'startMs'),
  );
});

// ---------- 基準値は PC ごと（Electron 版の 1.0.26 のリリースが、別の PC の基準値で止まった） ----------
test('基準値は PC ごと: 別の PC の基準値しか無ければ、比べる相手は無い（その PC の基準値を作る）', () => {
  const data = { machines: { [machineKey('AMD Ryzen 7 9800X3D 8-Core Processor           ')]: { metrics: base } } };
  assert.equal(baselineFor(data, '11th Gen Intel(R) Core(TM) i5-11320H @ 3.20GHz'), null);
  assert.deepEqual(baselineFor(data, 'AMD Ryzen 7 9800X3D 8-Core Processor           ').metrics, base);
});

test('基準値は PC ごと: この PC の基準値を書き足しても、ほかの PC の基準値は残る', () => {
  const ryzen = 'AMD Ryzen 7 9800X3D 8-Core Processor';
  const intel = '11th Gen Intel(R) Core(TM) i5-11320H @ 3.20GHz';
  const data = putBaseline({ machines: { [machineKey(ryzen)]: { metrics: base } } }, intel, { metrics: { ...base, startMs: 700 } });
  assert.deepEqual(baselineFor(data, ryzen).metrics, base);
  assert.equal(baselineFor(data, intel).metrics.startMs, 700);
});

test('基準値は PC ごと: 基準値のファイルがまだ無くても、この PC の分を書ける', () => {
  const data = putBaseline(undefined, 'CPU A', { metrics: base });
  assert.deepEqual(baselineFor(data, 'CPU A').metrics, base);
});

test('PC の名前: Electron 版の test/machine.js と同じ名前にする（Electron 版の基準値と同じ PC を並べるため）', () => {
  assert.equal(machineKey('11th Gen Intel(R) Core(TM) i5-11320H @ 3.20GHz'), '11th-Gen-Intel-Core-i5-11320H-3.20GHz');
  assert.equal(machineKey('AMD Ryzen 7 9800X3D 8-Core Processor           '), 'AMD-Ryzen-7-9800X3D-8-Core-Processor');
  assert.equal(machineKey(null), 'unknown');
  assert.equal(machineKey(), machineKey(os.cpus()[0]?.model));
});

// ---------- 揺れ ----------
test('揺れ: 回ごとの幅を中央値で割る。Electron 版 1.1.0 のときの揺れ（1306〜2210ms）は「揺れが大きい」になる', () => {
  assert.equal(spread([100, 100, 100]), 0);
  assert.equal(spread([90, 100, 110]), 0.2);
  assert.ok(spread([1306, 1320, 1347, 2210]) > SHAKY);
  assert.ok(spread([757, 760, 770, 790]) < SHAKY);
});

test('揺れ: 測らなかった回（null）は除き、1 回だけなら 0', () => {
  assert.equal(spread([null, null]), 0);
  assert.equal(spread([100]), 0);
  assert.equal(spread([null, 90, 110]), 0.2);
});

test('パーセンタイル: 近い順位の値。空なら NaN', () => {
  const v = Array.from({ length: 100 }, (_, i) => i + 1);
  assert.equal(percentile(v, 0.95), 95);
  assert.equal(percentile([3, 1, 2], 1), 3);
  assert.ok(Number.isNaN(percentile([], 0.5)));
});

// ---------- 足りない項目だけを書き足す（--add-new）。--write-baseline で劣化した値が基準にならないように ----------
test('足りない項目だけを書き足す: ある項目は、悪くなった値でも書き換えない', () => {
  const { metrics, added } = addMissing({ startMs: 2000, openMs: 300 }, { ...base, startMs: 9999, openMs: 9999, typeMs: 1.234 });
  assert.deepEqual(added, Object.keys(METRICS).filter((k) => !['startMs', 'openMs'].includes(k)));
  assert.equal(metrics.startMs, 2000);
  assert.equal(metrics.typeMs, 1.23);
});

test('足りない項目だけを書き足す: 測れなかった項目は書かず、足りない項目が無ければ何も変えない', () => {
  const { focusMs: _drop, ...partial } = base;
  assert.deepEqual(addMissing(partial, { ...partial, focusMs: null }), { metrics: partial, added: [] });
  assert.deepEqual(addMissing(base, { ...base, memMB: 999 }), { metrics: base, added: [] });
});

// ---------- jade-rs で足した物 ----------
test('Electron 版と並べる: 同じ名前の項目だけを並べ、範囲が同じで RATIO 倍以上悪く差も大きい項目を「遅い」にする', () => {
  // 起動は、Electron 版と同じ範囲（窓を作り始めてから）の startUiMs で並べる。main からの startMs では並べない
  const rows = compareElectron({ ...base, startMs: 2000, startUiMs: 500, openMs: 300, typeMs: 20 }, { startMs: 368.8, openMs: 99.5, typeMs: 2, heapMB: 12 });
  const by = Object.fromEntries(rows.map((r) => [r.key, r]));
  assert.deepEqual(Object.keys(by), Object.keys(METRICS).filter((k) => METRICS[k].electron));
  assert.equal(by.startMs.value, 500);
  assert.equal(by.startMs.worse, true); // 1.36 倍・差 131ms（下限 100ms より大きい）
  assert.equal(compareElectron({ startUiMs: 400 }, { startMs: 368.8 })[0].worse, false); // 差 31ms
  assert.equal(by.focusMs.electron, null); // Electron 版の基準値に無い
  assert.equal(by.focusMs.worse, false);
});

test('Electron 版と並べる: 範囲が違う項目（Electron 版は描くまでを含まない）は、10 倍でも「遅い」にせず、違いの説明を付ける', () => {
  const rows = compareElectron({ openMs: 300, typeMs: 20 }, { openMs: 99.5, typeMs: 2 });
  for (const key of ['openMs', 'typeMs']) {
    const r = rows.find((x) => x.key === key);
    assert.equal(r.worse, false);
    assert.match(r.scope, /描く/);
  }
});

test('混み具合: ビルド・ほかのセッションの E2E と jade-gpui・CPU が忙しい・空きメモリが少ないときは理由を返し、空いていれば null', () => {
  const quiet = { builds: 0, apps: 0, e2e: 0, cpu: 5, freeMB: 8000 };
  assert.equal(busyReason(quiet), null);
  assert.match(busyReason({ ...quiet, builds: 2 }), /ビルド/);
  assert.match(busyReason({ ...quiet, e2e: 1 }), /E2E/);
  assert.match(busyReason({ ...quiet, apps: 1 }), /jade-gpui/);
  assert.match(busyReason({ ...quiet, cpu: 60 }), /CPU/);
  assert.match(busyReason({ ...quiet, freeMB: 500 }), /空きメモリ/);
});
