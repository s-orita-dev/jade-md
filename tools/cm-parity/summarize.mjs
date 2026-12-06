// run.mjs が書いた食い違い（target/cm-parity/*.jsonl）を、操作ごとにまとめて Markdown の表にする。
//   node tools/cm-parity/summarize.mjs target/cm-parity/table.jsonl [ほかの .jsonl …]
//   同じ (本文・選択 | 見える位置, 操作) を 1 行にし、件数・出た本文・いちばん短い例（本文の候補・置いた所・両側の結果）を出す。
//   後に渡したファイルの本文の候補は、前のファイルの同じ本文の候補を置き換える（直した道具で 1 つの本文だけ流し直したとき）
import { readFileSync } from 'node:fs';
import { DOCS } from './vocab.mjs';

const files = process.argv.slice(2);
const byDoc = new Map();
for (const f of files) {
  const recs = readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
  const docs = new Set(recs.map((r) => r.run.doc));
  for (const d of docs) byDoc.set(d, recs.filter((r) => r.run.doc === d));
}
const recs = [...byDoc.values()].flat();
const groups = new Map();
for (const r of recs) {
  if (r.error) continue;
  const d = r.stateAt ?? r.view;
  const k = `${r.stateAt ? '本文・選択' : '見える位置'}\t${d.op}`;
  if (!groups.has(k)) groups.set(k, []);
  groups.get(k).push(r);
}
const esc = (s) => JSON.stringify(s).replace(/\|/g, '\\|');
const show = (s, sel) => {
  const [a, h] = sel;
  const lo = Math.max(0, Math.min(a, h) - 12);
  const hi = Math.min(s.length, Math.max(a, h) + 12);
  return `${esc(s.slice(lo, hi))}@${a === h ? a : `${a}〜${h}`}`;
};
console.log('| 種類 | 操作 | 件数 | 本文の候補 | 例（本文の候補・前 → CodeMirror ／ jade-rs） |');
console.log('|---|---|---|---|---|');
for (const [k, list] of [...groups].sort((a, b) => b[1].length - a[1].length)) {
  const [kind, op] = k.split('\t');
  const docs = [...new Set(list.map((r) => r.run.doc))];
  const ex = list.sort((a, b) => DOCS[a.run.doc].length - DOCS[b.run.doc].length)[0];
  const d = ex.stateAt ?? ex.view;
  const before = d.before ? show(d.before.text, d.before.sels[0]) : '';
  const res = ex.stateAt
    ? (d.kind === 'text' ? `${esc(d.cm.text.slice(0, 70))} ／ ${esc(d.rs.text.slice(0, 70))}` : `選択 ${JSON.stringify(d.cm.sels)} ／ ${JSON.stringify(d.rs.sels)}`)
    : `上の行 ${d.cm.topLine}・カーソル${d.cm.caretVisible ? '見える' : '見えない'} ／ 上の行 ${d.rs.topLine}・カーソル${d.rs.caretVisible ? '見える' : '見えない'}`;
  console.log(`| ${kind}（${d.kind}） | ${op} | ${list.length} | ${docs.join(' ')} | ${ex.run.doc}: ${before} → ${res} |`);
}
console.error(`${recs.length} 件（落ちた・返事なし ${recs.filter((r) => r.error).length}）、${groups.size} 組`);
