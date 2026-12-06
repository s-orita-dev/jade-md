// 突き合わせの結果を組（本文・選択 | 見える位置, 食い違いの種類, 操作）ごとに数え、既知の件数と比べる。
//   関門（tools/gate.ps1 の ② と ④）と夜の道具（nightly.mjs）が使う。既知の件数は known-quick.json・known-full.json
//   （run.mjs table --write-known で作る。直した波を取り込むたびに作り直す）
import { readFileSync, writeFileSync } from 'node:fs';

export const groupKey = (r) => {
  if (r.error) return 'error';
  const d = r.stateAt ?? r.view;
  return `${r.stateAt ? '本文・選択' : '見える位置'}(${d.kind})\t${d.op}`;
};

export function countGroups(records) {
  const m = {};
  for (const r of records) m[groupKey(r)] = (m[groupKey(r)] ?? 0) + 1;
  return m;
}

// before・after は { 組: 件数 }。消えた・減った・増えた・新しく出た組を返す
export function compareCounts(before, after) {
  const b = Object.entries(before);
  const a = Object.entries(after);
  return {
    gone: b.filter(([k]) => !(k in after)),
    fewer: b.filter(([k, n]) => k in after && after[k] < n).map(([k, n]) => [k, n, after[k]]),
    more: a.filter(([k, n]) => k in before && before[k] < n).map(([k, n]) => [k, before[k], n]),
    fresh: a.filter(([k]) => !(k in before)),
  };
}

export const total = (m) => Object.values(m).reduce((x, y) => x + y, 0);

// 比べた結果を文にする。増えた組・新しく出た組があれば bad
export function report(before, after) {
  const c = compareCounts(before, after);
  const lines = [`既知 ${Object.keys(before).length} 組 ${total(before)} 件 → 今 ${Object.keys(after).length} 組 ${total(after)} 件`];
  const show = (title, list, f) => {
    lines.push(`${title}（${list.length} 組）`);
    for (const x of list) lines.push(`  ${f(x)}`);
  };
  show('消えた組', c.gone, ([k, n]) => `${k.replace('\t', ' ')}: ${n} → 0`);
  show('減った組', c.fewer, ([k, n, m]) => `${k.replace('\t', ' ')}: ${n} → ${m}`);
  show('増えた組', c.more, ([k, n, m]) => `${k.replace('\t', ' ')}: ${n} → ${m}`);
  show('新しく出た組', c.fresh, ([k, n]) => `${k.replace('\t', ' ')}: 0 → ${n}`);
  // bad: 増えた組・新しく出た組（新しい食い違い）。stale: 減った組・消えた組（既知の件数が古い。直した波で作り直し忘れると、
  //   後で同じ組が戻っても見逃すので、関門ではこれも落とす。2026-12-01 のレビュー: 語彙から外した Alt+←→ の組が残っていた）
  return { text: lines.join('\n'), bad: c.more.length + c.fresh.length > 0, stale: c.gone.length + c.fewer.length > 0, ...c };
}

export const readKnown = (file) => JSON.parse(readFileSync(file, 'utf8'));
export function writeKnown(file, groups, meta) {
  writeFileSync(file, JSON.stringify({ ...meta, groups }, null, 1) + '\n');
}
